use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use sysinfo::System;

use crate::error::{AppError, AppResult};
use crate::fps::{event_time_now, FpsMeter, FpsProblem, FpsReading, FrameStats};
use crate::gpu::{card_in_use, is_nvidia, GpuCounters};
use crate::graphics;
use crate::models::{DetectedGame, GameId};
use crate::rollback::RollbackStore;
use crate::security::{run_system_binary, SystemBinary};
use crate::threads::ThreadLoad;

/// Each GPU reading costs roughly 70 ms of CPU, so sample sparingly while a match is on.
const SAMPLE_INTERVAL: Duration = Duration::from_secs(10);
/// Shorter sessions are lobby visits or crashes and would only mislead comparisons.
const MIN_SESSION_SECS: i64 = 120;
const LOW_RAM_MB: u64 = 700;
/// From here on, one thread has no time left and the rest of the game waits for it.
const BUSY_THREAD_PERCENT: f32 = 85.0;

/// NVML `clocks_event_reasons` bits.
const REASON_POWER_CAP: u64 = 0x04;
const REASON_THERMAL: u64 = 0x20 | 0x40;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuSample {
    pub usage_percent: Option<f32>,
    pub temperature_c: Option<f32>,
    pub power_w: Option<f32>,
    /// Watts allowed right now, and the most this GPU supports. Laptops shift the former
    /// between CPU and GPU every few seconds, so it says nothing about a user setting.
    pub power_limit_w: Option<f32>,
    pub power_max_w: Option<f32>,
    pub power_limited: bool,
    pub heat_limited: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Bottleneck {
    Ram,
    Heat,
    FpsCap,
    GpuPower,
    Gpu,
    Cpu,
    /// One thread is at its limit while the CPU as a whole is not.
    CpuThread,
    None,
}

/// Averages of one play session. `None` GPU fields mean there was no reading; temperature and
/// power come from NVIDIA's driver only.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PerfSession {
    pub id: i64,
    pub game: String,
    pub started_at_unix: i64,
    pub duration_secs: i64,
    pub cpu_avg: f32,
    /// The game's busiest thread, in percent of one CPU core.
    pub cpu_thread_avg: Option<f32>,
    pub ram_free_min_mb: u64,
    pub gpu_avg: Option<f32>,
    pub gpu_temp_max: Option<f32>,
    pub gpu_power_limit_w: Option<f32>,
    pub gpu_power_max_w: Option<f32>,
    /// Share (0..1) of samples in which the GPU was held back.
    pub power_limited_share: f32,
    pub heat_limited_share: f32,
    pub fps_cap: Option<u32>,
    pub fps_cap_low: bool,
    /// Measured frame rate; `None` when measuring was off or the game reports no frames.
    pub fps_avg: Option<f32>,
    pub fps_low: Option<f32>,
    /// Typed in by the player from the in-game counter; ZapBoost never reads the game itself.
    pub fps_seen: Option<u32>,
    pub bottleneck: Bottleneck,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PerfReport {
    /// The match being recorded right now; its `id` is 0 because it is not stored yet.
    pub live: Option<PerfSession>,
    pub live_gpu: Option<GpuSample>,
    pub live_cpu_percent: Option<f32>,
    pub live_cpu_thread_percent: Option<f32>,
    pub live_ram_free_mb: Option<u64>,
    pub live_fps: Option<f32>,
    pub fps: FpsStatus,
    pub sessions: Vec<PerfSession>,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FpsStatus {
    pub enabled: bool,
    /// Riot's games run under Vanguard, so measuring them is a separate choice.
    pub riot_games: bool,
    pub measuring: bool,
    pub problem: Option<FpsProblem>,
}

const KEY_FPS_ENABLED: &str = "fps_meter_enabled";
const KEY_FPS_RIOT: &str = "fps_meter_riot_games";

/// The game already runs as fast as its own FPS limit allows.
fn reaches_its_cap(s: &PerfSession) -> bool {
    match (s.fps_cap, s.fps_avg) {
        (Some(cap), Some(fps)) => cap > 0 && fps >= cap as f32 * 0.95,
        _ => false,
    }
}

/// Names the first thing holding FPS back, most harmful first.
pub fn find_bottleneck(s: &PerfSession) -> Bottleneck {
    let gpu = s.gpu_avg.unwrap_or(0.0);
    if s.ram_free_min_mb < LOW_RAM_MB {
        Bottleneck::Ram
    } else if s.heat_limited_share > 0.3 {
        Bottleneck::Heat
    } else if s.fps_cap_low {
        Bottleneck::FpsCap
    } else if gpu >= 80.0 && s.power_limited_share > 0.5 {
        Bottleneck::GpuPower
    } else if gpu >= 90.0 {
        Bottleneck::Gpu
    } else if s.cpu_avg >= 85.0 {
        Bottleneck::Cpu
    } else if s.cpu_thread_avg.is_some_and(|t| t >= BUSY_THREAD_PERCENT) && !reaches_its_cap(s) {
        Bottleneck::CpuThread
    } else {
        Bottleneck::None
    }
}

fn parse_gpu_sample(csv: &str) -> Option<GpuSample> {
    let fields: Vec<&str> = csv.lines().next()?.split(',').map(str::trim).collect();
    let [usage, temp, power, limit, max, reasons] = fields[..] else {
        return None;
    };
    let number = |raw: &str| raw.parse::<f32>().ok().filter(|v| v.is_finite());
    let reasons = u64::from_str_radix(reasons.trim_start_matches("0x"), 16).unwrap_or(0);
    let sample = GpuSample {
        usage_percent: number(usage),
        temperature_c: number(temp),
        power_w: number(power),
        power_limit_w: number(limit),
        power_max_w: number(max),
        power_limited: reasons & REASON_POWER_CAP != 0,
        heat_limited: reasons & REASON_THERMAL != 0,
    };
    sample.usage_percent.map(|_| sample)
}

/// Reads driver sensors through NVIDIA's own tool. Never touches the game process.
fn read_nvidia_sample() -> Option<GpuSample> {
    let output = run_system_binary(
        SystemBinary::NvidiaSmi,
        &[
            "--query-gpu=utilization.gpu,temperature.gpu,power.draw,enforced.power.limit,power.max_limit,clocks_throttle_reasons.active",
            "--format=csv,noheader,nounits",
        ],
    )
    .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_gpu_sample(&String::from_utf8_lossy(&output.stdout))
}

/// Readings about one running game. Each covers the time since the one before.
struct GameLoad {
    pid: u32,
    threads: ThreadLoad,
    cards: Option<GpuCounters>,
}

impl GameLoad {
    fn new(pid: u32) -> Self {
        Self {
            pid,
            threads: ThreadLoad::new(pid),
            cards: GpuCounters::open(),
        }
    }

    fn read_gpu(&self) -> Option<GpuSample> {
        let card = self
            .cards
            .as_ref()
            .and_then(|cards| card_in_use(&cards.read(), self.pid));
        // NVIDIA's tool adds temperature and power, but would describe an idle NVIDIA card while
        // the game runs on another one.
        let is_other_maker = card.is_some_and(|card| is_nvidia(card.luid) == Some(false));
        let detailed = if is_other_maker {
            None
        } else {
            read_nvidia_sample()
        };
        detailed.or_else(|| {
            card.map(|card| GpuSample {
                usage_percent: Some(card.usage_percent),
                ..GpuSample::default()
            })
        })
    }
}

#[derive(Clone)]
struct Recording {
    /// Riot games use their stable key, others their name.
    game: String,
    name: String,
    started_at_unix: i64,
    fps_cap: Option<u32>,
    fps_cap_low: bool,
    samples: u32,
    cpu_sum: f32,
    thread_samples: u32,
    thread_sum: f32,
    ram_free_min_mb: u64,
    gpu_samples: u32,
    gpu_sum: f32,
    gpu_temp_max: Option<f32>,
    power_limited: u32,
    heat_limited: u32,
    last_cpu: f32,
    last_thread: Option<f32>,
    last_ram_free_mb: u64,
    last_gpu: Option<GpuSample>,
    frames: Arc<Mutex<FrameStats>>,
}

impl Recording {
    fn new(game: &DetectedGame, now: i64) -> Self {
        let cap = (game.id == Some(GameId::TeamfightTactics))
            .then(graphics::read_tft_frame_cap)
            .flatten();
        Self {
            game: game
                .id
                .map_or_else(|| game.name.clone(), |id| id.as_str().into()),
            name: game.name.clone(),
            started_at_unix: now,
            fps_cap: cap,
            fps_cap_low: graphics::raised_frame_cap(cap).is_some(),
            samples: 0,
            cpu_sum: 0.0,
            thread_samples: 0,
            thread_sum: 0.0,
            ram_free_min_mb: u64::MAX,
            gpu_samples: 0,
            gpu_sum: 0.0,
            gpu_temp_max: None,
            power_limited: 0,
            heat_limited: 0,
            last_cpu: 0.0,
            last_thread: None,
            last_ram_free_mb: 0,
            last_gpu: None,
            frames: Arc::default(),
        }
    }

    fn fps(&self) -> FpsReading {
        self.frames
            .lock()
            .map(|frames| frames.reading(event_time_now()))
            .unwrap_or_default()
    }

    fn add(
        &mut self,
        cpu: f32,
        busiest_thread: Option<f32>,
        ram_free_mb: u64,
        gpu: Option<GpuSample>,
    ) {
        self.samples += 1;
        self.cpu_sum += cpu;
        if let Some(percent) = busiest_thread {
            self.thread_samples += 1;
            self.thread_sum += percent;
            self.last_thread = Some(percent);
        }
        self.ram_free_min_mb = self.ram_free_min_mb.min(ram_free_mb);
        self.last_cpu = cpu;
        self.last_ram_free_mb = ram_free_mb;
        if let Some(gpu) = gpu {
            self.gpu_samples += 1;
            self.gpu_sum += gpu.usage_percent.unwrap_or(0.0);
            if let Some(temp) = gpu.temperature_c {
                self.gpu_temp_max = Some(self.gpu_temp_max.map_or(temp, |max| max.max(temp)));
            }
            self.power_limited += u32::from(gpu.power_limited);
            self.heat_limited += u32::from(gpu.heat_limited);
            self.last_gpu = Some(gpu);
        }
    }

    fn summary(&self, now: i64) -> Option<PerfSession> {
        if self.samples == 0 {
            return None;
        }
        let share = |count: u32| {
            if self.gpu_samples == 0 {
                0.0
            } else {
                count as f32 / self.gpu_samples as f32
            }
        };
        let fps = self.fps();
        let mut session = PerfSession {
            id: 0,
            game: self.game.clone(),
            started_at_unix: self.started_at_unix,
            duration_secs: (now - self.started_at_unix).max(0),
            cpu_avg: self.cpu_sum / self.samples as f32,
            cpu_thread_avg: (self.thread_samples > 0)
                .then_some(self.thread_sum / self.thread_samples as f32),
            ram_free_min_mb: self.ram_free_min_mb,
            gpu_avg: (self.gpu_samples > 0).then_some(self.gpu_sum / self.gpu_samples as f32),
            gpu_temp_max: self.gpu_temp_max,
            gpu_power_limit_w: self.last_gpu.and_then(|g| g.power_limit_w),
            gpu_power_max_w: self.last_gpu.and_then(|g| g.power_max_w),
            power_limited_share: share(self.power_limited),
            heat_limited_share: share(self.heat_limited),
            fps_cap: self.fps_cap,
            fps_cap_low: self.fps_cap_low,
            fps_avg: fps.average,
            fps_low: fps.low,
            fps_seen: None,
            bottleneck: Bottleneck::None,
        };
        session.bottleneck = find_bottleneck(&session);
        Some(session)
    }
}

/// Records hardware load while a game runs, so changes can be compared match by match.
pub struct PerfRecorder {
    game: Mutex<Option<DetectedGame>>,
    recording: Mutex<Option<Recording>>,
    fps: Mutex<FpsStatus>,
    meter: Mutex<Option<FpsMeter>>,
}

impl PerfRecorder {
    pub fn new(store: &RollbackStore) -> Self {
        let is_on =
            |key: &str| matches!(store.get_setting(key), Ok(Some(value)) if value == "true");
        Self {
            game: Mutex::default(),
            recording: Mutex::default(),
            fps: Mutex::new(FpsStatus {
                enabled: is_on(KEY_FPS_ENABLED),
                riot_games: is_on(KEY_FPS_RIOT),
                ..FpsStatus::default()
            }),
            meter: Mutex::default(),
        }
    }

    pub fn set_fps_meter(
        &self,
        enabled: bool,
        riot_games: bool,
        store: &RollbackStore,
    ) -> AppResult<()> {
        store.set_setting(KEY_FPS_ENABLED, &enabled.to_string())?;
        store.set_setting(KEY_FPS_RIOT, &riot_games.to_string())?;
        {
            let mut fps = self.fps.lock().map_err(|_| AppError::StateLock)?;
            fps.enabled = enabled;
            fps.riot_games = riot_games;
            fps.problem = None;
        }
        // Take effect now rather than at the next sample.
        self.update_meter();
        Ok(())
    }

    /// Starts, moves or stops the frame counter to match the running game and the settings.
    fn update_meter(&self) {
        let game = self.game.lock().ok().and_then(|g| g.clone());
        let frames = self
            .recording
            .lock()
            .ok()
            .and_then(|r| r.as_ref().map(|r| (r.name.clone(), Arc::clone(&r.frames))));
        let (Ok(mut meter), Ok(mut fps)) = (self.meter.lock(), self.fps.lock()) else {
            return;
        };
        let target = match (game, frames) {
            (Some(game), Some((name, frames)))
                if game.name == name && may_measure(&fps, game.id) =>
            {
                Some((game.pid, frames))
            }
            _ => None,
        };
        let Some((pid, frames)) = target else {
            *meter = None;
            fps.measuring = false;
            return;
        };
        if meter.as_ref().is_some_and(|running| running.pid() == pid) {
            return;
        }
        *meter = None;
        match FpsMeter::start(pid, frames) {
            Ok(started) => {
                *meter = Some(started);
                fps.problem = None;
            }
            Err(problem) => fps.problem = Some(problem),
        }
        fps.measuring = meter.is_some();
    }

    /// Called by the automation watcher, which already looks for running games.
    pub fn set_active_game(&self, game: Option<&DetectedGame>) {
        if let Ok(mut guard) = self.game.lock() {
            *guard = game.cloned();
        }
    }

    pub fn report(&self, store: &RollbackStore) -> AppResult<PerfReport> {
        let recording = self
            .recording
            .lock()
            .map_err(|_| AppError::StateLock)?
            .clone();
        let live = recording
            .as_ref()
            .and_then(|r| r.summary(RollbackStore::now_unix()));
        let latest = recording.as_ref().filter(|_| live.is_some());
        Ok(PerfReport {
            live_gpu: latest.and_then(|r| r.last_gpu),
            live_cpu_percent: latest.map(|r| r.last_cpu),
            live_cpu_thread_percent: latest.and_then(|r| r.last_thread),
            live_ram_free_mb: latest.map(|r| r.last_ram_free_mb),
            live_fps: latest.and_then(|r| r.fps().current),
            fps: *self.fps.lock().map_err(|_| AppError::StateLock)?,
            live,
            sessions: store.list_perf_sessions()?,
        })
    }

    /// Stores the current session early, because the app is about to exit.
    pub fn finish(&self, store: &RollbackStore) {
        // Windows would keep tracing after the app is gone.
        if let Ok(mut meter) = self.meter.lock() {
            *meter = None;
        }
        let recording = self
            .recording
            .lock()
            .ok()
            .and_then(|mut guard| guard.take());
        save_session(recording, store);
    }

    fn tick(&self, sys: &mut System, load: &mut Option<GameLoad>, store: &RollbackStore) {
        let game = self.game.lock().ok().and_then(|g| g.clone());
        let now = RollbackStore::now_unix();

        let finished = {
            let Ok(mut guard) = self.recording.lock() else {
                return;
            };
            let same_run = matches!((&*guard, &game), (Some(r), Some(g)) if r.name == g.name);
            if same_run {
                None
            } else {
                let previous = guard.take();
                *guard = game.as_ref().map(|g| Recording::new(g, now));
                previous
            }
        };
        save_session(finished, store);
        self.update_meter();
        let Some(game) = game else {
            *load = None;
            return;
        };

        sys.refresh_cpu_usage();
        sys.refresh_memory();
        let cpu = sys.global_cpu_usage();
        let ram_free_mb = sys.available_memory() / (1024 * 1024);
        // Read outside the lock: the driver tool may take a moment to answer.
        let (gpu, busiest_thread) = match load {
            Some(load) if load.pid == game.pid => (load.read_gpu(), load.threads.busiest_percent()),
            // A new game: what it uses shows from the next sample on.
            _ => {
                *load = Some(GameLoad::new(game.pid));
                (None, None)
            }
        };
        if let Ok(mut guard) = self.recording.lock() {
            if let Some(recording) = guard.as_mut() {
                recording.add(cpu, busiest_thread, ram_free_mb, gpu);
            }
        }
    }
}

fn may_measure(fps: &FpsStatus, riot_id: Option<GameId>) -> bool {
    fps.enabled && (riot_id.is_none() || fps.riot_games)
}

fn save_session(recording: Option<Recording>, store: &RollbackStore) {
    if let Some(session) = recording.and_then(|r| r.summary(RollbackStore::now_unix())) {
        if session.duration_secs >= MIN_SESSION_SECS {
            let _ = store.insert_perf_session(&session);
        }
    }
}

pub fn start_recorder(recorder: Arc<PerfRecorder>, store: Arc<RollbackStore>) {
    let _ = std::thread::Builder::new()
        .name("zapboost-perf".into())
        .spawn(move || {
            let mut sys = System::new();
            let mut load = None;
            loop {
                // CPU usage is the average since the previous refresh, i.e. over this interval.
                sys.refresh_cpu_usage();
                std::thread::sleep(SAMPLE_INTERVAL);
                recorder.tick(&mut sys, &mut load, &store);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(line: &str) -> GpuSample {
        parse_gpu_sample(line).expect("valid sample")
    }

    fn game() -> DetectedGame {
        DetectedGame {
            id: Some(GameId::Valorant),
            name: "Valorant".into(),
            process_name: "VALORANT-Win64-Shipping.exe".into(),
            pid: 42,
            memory_mb: 0,
            cpu_percent: 0.0,
        }
    }

    #[test]
    fn parses_nvidia_sensor_lines() {
        let capped = sample("57, 71, 44.47, 45.00, 75.00, 0x0000000000000004\r\n");
        assert_eq!(capped.usage_percent, Some(57.0));
        assert_eq!(capped.power_max_w, Some(75.0));
        assert!(capped.power_limited && !capped.heat_limited);

        let hot = sample("99, 87, [N/A], [N/A], [N/A], 0x0000000000000020");
        assert!(hot.heat_limited && !hot.power_limited);
        assert_eq!(hot.power_w, None);

        assert_eq!(parse_gpu_sample(""), None);
        assert_eq!(parse_gpu_sample("NVIDIA-SMI has failed"), None);
    }

    #[test]
    fn measures_riot_games_only_when_allowed() {
        let status = |enabled, riot_games| FpsStatus {
            enabled,
            riot_games,
            ..FpsStatus::default()
        };
        let riot = Some(GameId::Valorant);
        assert!(!may_measure(&status(false, true), None));
        assert!(may_measure(&status(true, false), None));
        assert!(!may_measure(&status(true, false), riot));
        assert!(may_measure(&status(true, true), riot));

        let store = RollbackStore::open_in_memory().expect("in-memory db");
        let recorder = PerfRecorder::new(&store);
        assert!(
            !recorder.report(&store).expect("report").fps.enabled,
            "off by default"
        );
        recorder.set_fps_meter(true, false, &store).expect("saved");
        let fps = PerfRecorder::new(&store)
            .report(&store)
            .expect("report")
            .fps;
        assert!(fps.enabled && !fps.riot_games && !fps.measuring);
    }

    #[test]
    fn averages_a_session_and_names_the_bottleneck() {
        let mut rec = Recording::new(&game(), 1_000);
        assert!(rec.summary(1_000).is_none());
        rec.add(40.0, None, 4_000, Some(sample("90, 70, 45, 45, 75, 0x4")));
        rec.add(
            60.0,
            Some(70.0),
            3_000,
            Some(sample("100, 76, 45, 45, 75, 0x4")),
        );
        let s = rec.summary(1_200).expect("has samples");
        assert_eq!((s.cpu_avg, s.gpu_avg), (50.0, Some(95.0)));
        assert_eq!(s.cpu_thread_avg, Some(70.0), "only what was read");
        assert_eq!((s.gpu_temp_max, s.ram_free_min_mb), (Some(76.0), 3_000));
        assert_eq!(s.duration_secs, 200);
        assert_eq!(s.bottleneck, Bottleneck::GpuPower);

        let with = |edit: fn(&mut PerfSession)| {
            let mut copy = s.clone();
            edit(&mut copy);
            find_bottleneck(&copy)
        };
        assert_eq!(with(|s| s.ram_free_min_mb = 300), Bottleneck::Ram);
        assert_eq!(with(|s| s.heat_limited_share = 0.5), Bottleneck::Heat);
        assert_eq!(with(|s| s.fps_cap_low = true), Bottleneck::FpsCap);
        assert_eq!(with(|s| s.power_limited_share = 0.2), Bottleneck::Gpu);
        assert_eq!(with(|s| s.gpu_avg = Some(55.0)), Bottleneck::None);
        assert_eq!(
            with(|s| {
                s.gpu_avg = None;
                s.cpu_avg = 92.0;
            }),
            Bottleneck::Cpu
        );

        // The GPU waits and the CPU looks idle, yet one thread has nothing left to give.
        let one_thread = |s: &mut PerfSession| {
            s.gpu_avg = Some(59.0);
            s.cpu_avg = 34.0;
            s.cpu_thread_avg = Some(93.0);
        };
        let mut limited = s.clone();
        one_thread(&mut limited);
        assert_eq!(find_bottleneck(&limited), Bottleneck::CpuThread);
        limited.fps_cap = Some(120);
        assert_eq!(find_bottleneck(&limited), Bottleneck::CpuThread);
        limited.fps_avg = Some(119.0);
        assert_eq!(find_bottleneck(&limited), Bottleneck::None, "at its limit");
    }
}
