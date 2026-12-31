//! Counts frames through Event Tracing for Windows. Windows itself reports each time a program
//! hands a finished frame to DXGI or Direct3D 9; nothing is injected into the game and its memory
//! is never read. Tracing is limited to the one process being measured.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::Serialize;

/// Timestamps count 100-nanosecond steps.
const SECOND: i64 = 10_000_000;
/// Longer pauses are loading screens or a minimised game, not slow frames.
const MAX_FRAME: i64 = SECOND;
const BUCKET: i64 = 1_000; // 0.1 ms
const BUCKETS: usize = (MAX_FRAME / BUCKET) as usize;
/// The slowest 1% means nothing for a handful of frames.
const MIN_FRAMES_FOR_LOW: u64 = 500;
/// Launchers and overlays inside the game process have swap chains of their own.
const MAX_CHAINS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FpsProblem {
    NeedsAdmin,
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FpsReading {
    /// Frames in the most recent second; `None` when nothing was drawn lately.
    pub current: Option<f32>,
    pub average: Option<f32>,
    /// The frame rate that 99% of frames reach or beat.
    pub low: Option<f32>,
}

/// Frame times of one swap chain, kept as a histogram so long sessions stay small.
struct Chain {
    last: i64,
    frames: u64,
    time: i64,
    histogram: Vec<u32>,
    recent: std::collections::VecDeque<i64>,
}

impl Chain {
    fn new(first: i64) -> Self {
        Self {
            last: first,
            frames: 0,
            time: 0,
            histogram: vec![0; BUCKETS],
            recent: std::collections::VecDeque::from([first]),
        }
    }

    fn present(&mut self, at: i64) {
        let frame = at - self.last;
        if frame <= 0 {
            return;
        }
        self.last = at;
        self.recent.push_back(at);
        while self.recent.front().is_some_and(|t| at - t >= SECOND) {
            self.recent.pop_front();
        }
        if frame < MAX_FRAME {
            self.frames += 1;
            self.time += frame;
            self.histogram[(frame / BUCKET) as usize] += 1;
        }
    }

    fn low(&self) -> Option<f32> {
        if self.frames < MIN_FRAMES_FOR_LOW {
            return None;
        }
        let mut left = self.frames / 100;
        for (bucket, count) in self.histogram.iter().enumerate().rev() {
            if u64::from(*count) > left {
                let middle = (bucket as f32 + 0.5) * BUCKET as f32;
                return Some(SECOND as f32 / middle);
            }
            left -= u64::from(*count);
        }
        None
    }
}

#[derive(Default)]
pub struct FrameStats {
    chains: HashMap<u64, Chain>,
}

impl FrameStats {
    fn present(&mut self, chain: u64, at: i64) {
        if let Some(known) = self.chains.get_mut(&chain) {
            known.present(at);
        } else if self.chains.len() < MAX_CHAINS {
            self.chains.insert(chain, Chain::new(at));
        }
    }

    /// Describes the busiest swap chain, which is the game's own picture.
    pub fn reading(&self, now: i64) -> FpsReading {
        let Some(chain) = self.chains.values().max_by_key(|chain| chain.frames) else {
            return FpsReading::default();
        };
        // Events arrive in batches about a second late, so allow for some delay.
        let is_recent = now - chain.last < 5 * SECOND;
        FpsReading {
            current: is_recent.then_some(chain.recent.len() as f32),
            average: (chain.time >= SECOND)
                .then_some(chain.frames as f32 * SECOND as f32 / chain.time as f32),
            low: chain.low(),
        }
    }
}

/// Now, in the unit and epoch that Windows stamps events with.
pub fn event_time_now() -> i64 {
    const UNIX_EPOCH_IN_1601_SECONDS: i64 = 11_644_473_600;
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| {
            UNIX_EPOCH_IN_1601_SECONDS * SECOND + (now.as_nanos() / 100) as i64
        })
}

#[cfg(windows)]
pub use etw::FpsMeter;

#[cfg(windows)]
#[allow(unsafe_code)]
mod etw {
    use super::{Arc, FpsProblem, FrameStats, Mutex};
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::thread::JoinHandle;

    use windows_sys::core::GUID;
    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_MORE_DATA, ERROR_SUCCESS, ERROR_WMI_INSTANCE_NOT_FOUND,
    };
    use windows_sys::Win32::System::Diagnostics::Etw::{
        CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW,
        CONTROLTRACE_HANDLE, ENABLE_TRACE_PARAMETERS, ENABLE_TRACE_PARAMETERS_VERSION_2,
        EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_FILTER_DESCRIPTOR, EVENT_FILTER_TYPE_EVENT_ID,
        EVENT_FILTER_TYPE_PID, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW,
        EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, PROCESS_TRACE_MODE_EVENT_RECORD,
        PROCESS_TRACE_MODE_REAL_TIME, TRACE_LEVEL_INFORMATION, WNODE_FLAG_TRACED_GUID,
    };

    const SESSION_NAME: &str = "ZapBoostFps";
    const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
    const D3D9: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
    const PRESENT_KEYWORD: u64 = 0x2;
    /// `Present` and `PresentMultiplaneOverlay`, start events only.
    const DXGI_PRESENTS: [u16; 2] = [42, 55];
    const D3D9_PRESENTS: [u16; 1] = [1];
    /// The program only asks whether presenting would work; no frame is shown.
    const DXGI_PRESENT_TEST: u32 = 0x1;
    const HEADER_IS_32_BIT: u16 = 0x20;
    const QUERY_PERFORMANCE_COUNTER: u32 = 1;

    type Shared = Mutex<FrameStats>;

    /// `EVENT_TRACE_PROPERTIES` with the room for the session name that Windows writes behind it.
    #[repr(C)]
    struct Properties {
        base: EVENT_TRACE_PROPERTIES,
        name: [u16; 64],
    }

    fn properties() -> Properties {
        // SAFETY: both are plain C data for which all-zero bytes are valid.
        let mut p: Properties = unsafe { zeroed() };
        p.base.Wnode.BufferSize = size_of::<Properties>() as u32;
        p.base.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        p.base.Wnode.ClientContext = QUERY_PERFORMANCE_COUNTER;
        p.base.BufferSize = 64;
        p.base.MinimumBuffers = 4;
        p.base.MaximumBuffers = 16;
        p.base.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        p.base.FlushTimer = 1;
        p.base.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
        p
    }

    fn session_name() -> Vec<u16> {
        SESSION_NAME.encode_utf16().chain(Some(0)).collect()
    }

    /// Stops our session by name. Windows keeps sessions alive after a crash, so this also runs
    /// before starting a new one. Returns whether the session is gone.
    fn stop_session() -> bool {
        let name = session_name();
        let mut p = properties();
        // SAFETY: `name` is NUL-terminated and `p` has space for the name, as its sizes state.
        let status = unsafe {
            ControlTraceW(
                CONTROLTRACE_HANDLE { Value: 0 },
                name.as_ptr(),
                &mut p.base,
                EVENT_TRACE_CONTROL_STOP,
            )
        };
        // "More data" only means the statistics did not fit; the session did stop.
        matches!(
            status,
            ERROR_SUCCESS | ERROR_MORE_DATA | ERROR_WMI_INSTANCE_NOT_FOUND
        )
    }

    /// Asks `provider` for the given events, from process `pid` only.
    fn enable(session: CONTROLTRACE_HANDLE, provider: &GUID, pid: u32, events: &[u16]) -> u32 {
        // EVENT_FILTER_EVENT_ID: FilterIn = 1, Reserved = 0, Count, then the ids.
        let mut ids: Vec<u16> = vec![1, events.len() as u16];
        ids.extend(events);
        let mut filters = [
            EVENT_FILTER_DESCRIPTOR {
                Ptr: std::ptr::from_ref(&pid) as u64,
                Size: size_of::<u32>() as u32,
                Type: EVENT_FILTER_TYPE_PID,
            },
            EVENT_FILTER_DESCRIPTOR {
                Ptr: ids.as_ptr() as u64,
                Size: (ids.len() * size_of::<u16>()) as u32,
                Type: EVENT_FILTER_TYPE_EVENT_ID,
            },
        ];
        // SAFETY: every pointer refers to a local that outlives the call, which copies them.
        unsafe {
            let mut parameters: ENABLE_TRACE_PARAMETERS = zeroed();
            parameters.Version = ENABLE_TRACE_PARAMETERS_VERSION_2;
            parameters.EnableFilterDesc = filters.as_mut_ptr();
            parameters.FilterDescCount = filters.len() as u32;
            EnableTraceEx2(
                session,
                provider,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                TRACE_LEVEL_INFORMATION as u8,
                PRESENT_KEYWORD,
                0,
                0,
                &parameters,
            )
        }
    }

    fn same_guid(a: &GUID, b: &GUID) -> bool {
        (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
    }

    /// Reads the swap chain address and flags that both present events start with.
    fn parse_present(data: &[u8], pointer_size: usize) -> Option<(u64, u32)> {
        if data.len() < pointer_size {
            return None;
        }
        let (pointer, rest) = data.split_at(pointer_size);
        let mut chain = [0u8; 8];
        chain[..pointer_size].copy_from_slice(pointer);
        let flags = rest.first_chunk::<4>()?;
        Some((u64::from_le_bytes(chain), u32::from_le_bytes(*flags)))
    }

    unsafe extern "system" fn on_event(event: *mut EVENT_RECORD) {
        // SAFETY: Windows passes a valid record for the duration of the call. `UserContext` is the
        // `Shared` that the processing thread keeps alive until `ProcessTrace` has returned.
        let (event, shared) = unsafe {
            let event = &*event;
            (event, &*event.UserContext.cast::<Shared>())
        };
        let header = &event.EventHeader;
        let is_dxgi = same_guid(&header.ProviderId, &DXGI);
        let wanted: &[u16] = if is_dxgi {
            &DXGI_PRESENTS
        } else if same_guid(&header.ProviderId, &D3D9) {
            &D3D9_PRESENTS
        } else {
            return;
        };
        if !wanted.contains(&header.EventDescriptor.Id) || event.UserData.is_null() {
            return;
        }
        // SAFETY: Windows guarantees `UserDataLength` readable bytes at `UserData`.
        let data = unsafe {
            std::slice::from_raw_parts(
                event.UserData.cast::<u8>(),
                usize::from(event.UserDataLength),
            )
        };
        let pointer_size = if header.Flags & HEADER_IS_32_BIT != 0 {
            4
        } else {
            8
        };
        let Some((chain, flags)) = parse_present(data, pointer_size) else {
            return;
        };
        if is_dxgi && flags & DXGI_PRESENT_TEST != 0 {
            return;
        }
        if let Ok(mut stats) = shared.lock() {
            stats.present(chain, header.TimeStamp);
        }
    }

    /// Measures one process until dropped.
    pub struct FpsMeter {
        pid: u32,
        thread: Option<JoinHandle<()>>,
    }

    impl FpsMeter {
        pub fn start(pid: u32, stats: Arc<Shared>) -> Result<Self, FpsProblem> {
            stop_session();
            let name = session_name();
            let mut session = CONTROLTRACE_HANDLE { Value: 0 };
            let mut p = properties();
            // SAFETY: `name` is NUL-terminated and `p` has space for the name.
            let status = unsafe { StartTraceW(&mut session, name.as_ptr(), &mut p.base) };
            match status {
                ERROR_SUCCESS => {}
                ERROR_ACCESS_DENIED => return Err(FpsProblem::NeedsAdmin),
                _ => return Err(FpsProblem::Failed),
            }

            let dxgi = enable(session, &DXGI, pid, &DXGI_PRESENTS);
            // Only old games use Direct3D 9, so its failure alone does not matter.
            enable(session, &D3D9, pid, &D3D9_PRESENTS);
            if dxgi != ERROR_SUCCESS {
                stop_session();
                return Err(if dxgi == ERROR_ACCESS_DENIED {
                    FpsProblem::NeedsAdmin
                } else {
                    FpsProblem::Failed
                });
            }

            let thread = std::thread::Builder::new()
                .name("zapboost-fps".into())
                .spawn(move || read_events(&stats));
            match thread {
                Ok(thread) => Ok(Self {
                    pid,
                    thread: Some(thread),
                }),
                Err(_) => {
                    stop_session();
                    Err(FpsProblem::Failed)
                }
            }
        }

        pub fn pid(&self) -> u32 {
            self.pid
        }
    }

    impl Drop for FpsMeter {
        fn drop(&mut self) {
            // Ending the session makes `ProcessTrace` return, which ends the thread. If Windows
            // refuses, leave the thread behind: it owns its data, and waiting would hang the app.
            if let (true, Some(thread)) = (stop_session(), self.thread.take()) {
                let _ = thread.join();
            }
        }
    }

    /// Delivers events to `stats` until the session ends.
    fn read_events(stats: &Arc<Shared>) {
        let mut name = session_name();
        // SAFETY: the zeroed struct is valid C data; `name` and `stats` outlive `ProcessTrace`,
        // the only user of these pointers, because it blocks until the session ends.
        unsafe {
            let mut log: EVENT_TRACE_LOGFILEW = zeroed();
            log.LoggerName = name.as_mut_ptr();
            log.Anonymous1.ProcessTraceMode =
                PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            log.Anonymous2.EventRecordCallback = Some(on_event);
            log.Context = Arc::as_ptr(stats) as *mut c_void;
            let trace = OpenTraceW(&mut log);
            // INVALID_PROCESSTRACE_HANDLE
            if trace.Value == u64::MAX {
                return;
            }
            ProcessTrace(&trace, 1, std::ptr::null(), std::ptr::null());
            CloseTrace(trace);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_present_events_of_both_architectures() {
            let mut wide = 0x1122_3344_5566_7788_u64.to_le_bytes().to_vec();
            wide.extend(1u32.to_le_bytes());
            wide.extend([9; 12]);
            assert_eq!(parse_present(&wide, 8), Some((0x1122_3344_5566_7788, 1)));

            let mut narrow = 0xAABB_CCDD_u32.to_le_bytes().to_vec();
            narrow.extend(0u32.to_le_bytes());
            assert_eq!(parse_present(&narrow, 4), Some((0xAABB_CCDD, 0)));
            assert_eq!(parse_present(&narrow, 8), None);
            assert_eq!(parse_present(&[], 4), None);
        }
    }
}

#[cfg(not(windows))]
pub struct FpsMeter;

#[cfg(not(windows))]
impl FpsMeter {
    pub fn start(_pid: u32, _stats: Arc<Mutex<FrameStats>>) -> Result<Self, FpsProblem> {
        Err(FpsProblem::Failed)
    }

    pub fn pid(&self) -> u32 {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = SECOND / 1000;

    fn close(actual: Option<f32>, expected: f32) -> bool {
        actual.is_some_and(|value| (value - expected).abs() <= expected * 0.02)
    }

    #[test]
    fn measures_average_and_slowest_frames() {
        let mut stats = FrameStats::default();
        assert_eq!(stats.reading(0), FpsReading::default());

        // 10 ms frames, with 2% of them taking 40 ms.
        let mut now = SECOND;
        for frame in 0..5_000 {
            now += if frame % 50 == 0 { 40 * MS } else { 10 * MS };
            stats.present(1, now);
        }
        let reading = stats.reading(now);
        assert!(close(reading.average, 1000.0 / 10.6), "{reading:?}");
        assert!(close(reading.low, 25.0), "{reading:?}");
        assert!(reading
            .current
            .is_some_and(|fps| (90.0..=101.0).contains(&fps)));

        // Rare hitches below 1% do not define the low.
        let mut smooth = FrameStats::default();
        let mut at = SECOND;
        for frame in 0..5_000 {
            at += if frame % 500 == 0 { 40 * MS } else { 10 * MS };
            smooth.present(1, at);
        }
        assert!(close(smooth.reading(at).low, 100.0));
    }

    #[test]
    fn skips_pauses_and_follows_the_main_picture() {
        let mut stats = FrameStats::default();
        let mut now = SECOND;
        for _ in 0..600 {
            now += 5 * MS;
            stats.present(1, now);
        }
        now += 30 * SECOND; // loading screen
        for frame in 0..600 {
            now += 5 * MS;
            stats.present(1, now);
            if frame % 10 == 0 {
                stats.present(2, now); // a small overlay
            }
        }
        let reading = stats.reading(now);
        assert!(close(reading.average, 200.0), "{reading:?}");
        assert!(close(reading.low, 200.0), "{reading:?}");
        assert_eq!(stats.reading(now + 10 * SECOND).current, None, "minimised");
        assert!(stats.reading(now + 10 * SECOND).average.is_some());
    }

    #[test]
    fn needs_enough_frames_for_the_low() {
        let mut stats = FrameStats::default();
        for frame in 1..=300 {
            stats.present(7, frame * 10 * MS);
        }
        let reading = stats.reading(300 * 10 * MS);
        assert!(close(reading.average, 100.0));
        assert_eq!(reading.low, None);
    }
}
