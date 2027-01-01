//! Reads how busy each graphics card is from the counters Windows keeps for every maker's card,
//! the same ones Task Manager shows.

use std::collections::HashMap;

/// How busy the card that draws a game is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardLoad {
    /// Windows' identifier of the card until the next restart.
    pub luid: u64,
    pub usage_percent: f32,
}

/// One part of a card, such as 3D or video decoding, as used by one process.
#[derive(Debug, PartialEq)]
struct EngineUse {
    pid: u32,
    luid: u64,
    engine: u32,
    percent: f64,
}

/// Takes apart a counter name such as
/// `pid_1234_luid_0x00000000_0x0000D1A3_phys_0_eng_3_engtype_3D`.
fn parse_engine(name: &str, percent: f64) -> Option<EngineUse> {
    let parts: Vec<&str> = name.split('_').collect();
    let after = |label: &str| {
        let at = parts.iter().position(|part| *part == label)?;
        parts.get(at + 1).copied()
    };
    let hex = |text: &str| u64::from_str_radix(text.trim_start_matches("0x"), 16).ok();
    let luid_at = parts.iter().position(|part| *part == "luid")?;
    Some(EngineUse {
        pid: after("pid")?.parse().ok()?,
        luid: hex(parts.get(luid_at + 1)?)? << 32 | hex(parts.get(luid_at + 2)?)?,
        engine: after("eng")?.parse().ok()?,
        percent,
    })
}

/// Finds the card the game keeps busiest and reports that card's most loaded engine, counting
/// every program that uses it.
pub fn card_in_use(counters: &[(String, f64)], pid: u32) -> Option<CardLoad> {
    let engines: Vec<EngineUse> = counters
        .iter()
        .filter_map(|(name, percent)| parse_engine(name, *percent))
        .collect();

    let mut by_game: HashMap<u64, f64> = HashMap::new();
    for engine in engines.iter().filter(|engine| engine.pid == pid) {
        *by_game.entry(engine.luid).or_default() += engine.percent;
    }
    let (luid, _) = by_game
        .into_iter()
        .filter(|(_, percent)| *percent > 0.0)
        .max_by(|a, b| a.1.total_cmp(&b.1))?;

    let mut totals: HashMap<u32, f64> = HashMap::new();
    for engine in engines.iter().filter(|engine| engine.luid == luid) {
        *totals.entry(engine.engine).or_default() += engine.percent;
    }
    let usage = totals.into_values().max_by(f64::total_cmp)?;
    Some(CardLoad {
        luid,
        usage_percent: usage.clamp(0.0, 100.0) as f32,
    })
}

/// Whether NVIDIA made this card; `None` when Windows has no record of it.
#[cfg(windows)]
pub fn is_nvidia(luid: u64) -> Option<bool> {
    use winreg::{enums::*, RegKey};
    const NVIDIA: u32 = 0x10DE;

    let cards = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(r"SOFTWARE\Microsoft\DirectX", KEY_READ)
        .ok()?;
    let vendor = cards.enum_keys().flatten().find_map(|name| {
        let card = cards.open_subkey_with_flags(name, KEY_READ).ok()?;
        (card.get_value::<u64, _>("AdapterLuid").ok()? == luid)
            .then(|| card.get_value::<u32, _>("VendorId").ok())?
    })?;
    Some(vendor == NVIDIA)
}

#[cfg(not(windows))]
pub fn is_nvidia(_luid: u64) -> Option<bool> {
    None
}

#[cfg(windows)]
pub use pdh::GpuCounters;

#[cfg(windows)]
#[allow(unsafe_code)]
mod pdh {
    use std::mem::size_of;

    use windows_sys::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W,
        PDH_FMT_DOUBLE, PDH_MORE_DATA,
    };

    const SUCCESS: u32 = 0;
    const COUNTER: &str = r"\GPU Engine(*)\Utilization Percentage";

    /// An open question to Windows' performance counters. Each reading covers the time since the
    /// one before.
    pub struct GpuCounters {
        query: isize,
        counter: isize,
    }

    impl GpuCounters {
        pub fn open() -> Option<Self> {
            let path: Vec<u16> = COUNTER.encode_utf16().chain(Some(0)).collect();
            let mut counters = Self {
                query: 0,
                counter: 0,
            };
            // SAFETY: a null source means live data; the handle is written to a local.
            let status = unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut counters.query) };
            if status != SUCCESS {
                // Nothing was opened, so there is nothing to close.
                std::mem::forget(counters);
                return None;
            }
            // SAFETY: the query is open and `path` is NUL-terminated.
            let status = unsafe {
                PdhAddEnglishCounterW(counters.query, path.as_ptr(), 0, &mut counters.counter)
            };
            // The first look only marks the start of the first reading.
            (status == SUCCESS && counters.collect()).then_some(counters)
        }

        fn collect(&self) -> bool {
            // SAFETY: the query stays open until `self` is dropped.
            unsafe { PdhCollectQueryData(self.query) == SUCCESS }
        }

        /// The load of every engine of every card, per process, named as Windows names them.
        pub fn read(&self) -> Vec<(String, f64)> {
            if !self.collect() {
                return Vec::new();
            }
            let (mut size, mut count) = (0u32, 0u32);
            // SAFETY: without a buffer this only reports the size needed.
            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    std::ptr::null_mut(),
                )
            };
            if status != PDH_MORE_DATA {
                return Vec::new();
            }
            // Whole 64-bit words keep the items, which hold pointers and doubles, aligned.
            let mut buffer = vec![0u64; (size as usize).div_ceil(size_of::<u64>())];
            let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            // SAFETY: the buffer is writable for at least `size` bytes.
            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    items,
                )
            };
            if status != SUCCESS {
                return Vec::new();
            }
            // SAFETY: Windows has written `count` items to the start of the buffer.
            let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
            items
                .iter()
                .filter(|item| {
                    matches!(
                        item.FmtValue.CStatus,
                        PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA
                    )
                })
                .map(|item| {
                    // SAFETY: the value was requested as a double, and each name is a
                    // NUL-terminated string stored behind the items in the same buffer.
                    unsafe { (wide_text(item.szName), item.FmtValue.Anonymous.doubleValue) }
                })
                .collect()
        }
    }

    impl Drop for GpuCounters {
        fn drop(&mut self) {
            // SAFETY: the query was opened by `open` and is closed only here.
            unsafe { PdhCloseQuery(self.query) };
        }
    }

    /// # Safety
    /// `text` must point to a NUL-terminated UTF-16 string.
    unsafe fn wide_text(text: *const u16) -> String {
        // SAFETY: the caller promises a terminator, so every step stays inside the string.
        unsafe {
            let length = (0..).take_while(|at| *text.add(*at) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
        }
    }
}

#[cfg(not(windows))]
pub struct GpuCounters;

#[cfg(not(windows))]
impl GpuCounters {
    pub fn open() -> Option<Self> {
        None
    }

    pub fn read(&self) -> Vec<(String, f64)> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_card_that_draws_the_game() {
        let counter = |pid: u32, card: u32, engine: u32, kind: &str, percent: f64| {
            let name = format!(
                "pid_{pid}_luid_0x00000000_0x{card:08X}_phys_0_eng_{engine}_engtype_{kind}"
            );
            (name, percent)
        };
        let (intel, nvidia) = (0x125BC, 0x129EA);
        let counters = [
            counter(7, intel, 0, "3D", 1.5),
            counter(7, nvidia, 0, "3D", 60.0),
            counter(7, nvidia, 4, "Copy", 8.0),
            counter(8, nvidia, 0, "3D", 10.0),
            counter(9, intel, 0, "3D", 95.0),
            ("_Total".into(), 100.0),
        ];
        // Another program's 10% runs on the same engine; the copy engine is counted apart.
        assert_eq!(
            card_in_use(&counters, 7),
            Some(CardLoad {
                luid: nvidia.into(),
                usage_percent: 70.0
            })
        );
        assert_eq!(
            card_in_use(&counters, 9).map(|c| c.luid),
            Some(intel.into())
        );
        assert_eq!(card_in_use(&counters, 1), None, "not drawing anything");
    }

    #[test]
    fn reads_both_halves_of_the_card_identifier() {
        let engine = parse_engine(
            "pid_12_luid_0x00000001_0x0000ab_phys_0_eng_3_engtype_3d",
            4.0,
        );
        assert_eq!(
            engine,
            Some(EngineUse {
                pid: 12,
                luid: 0x1_0000_00AB,
                engine: 3,
                percent: 4.0
            })
        );
        assert_eq!(
            parse_engine("pid_x_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 1.0),
            None
        );
        assert_eq!(parse_engine("", 1.0), None);
    }
}
