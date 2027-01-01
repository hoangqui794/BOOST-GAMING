//! Tells how busy the busiest thread of a game is. Most games do the bulk of their work in one
//! thread, so a CPU that looks idle overall can still be what holds the frame rate back.
//!
//! Windows lists the time used by every thread of every process in one go, as Task Manager shows
//! it. The game itself is never opened.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// CPU time each thread has used so far, by thread id, in 100-nanosecond steps.
type ThreadTimes = HashMap<u32, u64>;

/// Busiest thread's share of one CPU core, in percent.
fn busiest_share(before: &ThreadTimes, now: &ThreadTimes, elapsed: Duration) -> Option<f32> {
    let steps = elapsed.as_nanos() as f64 / 100.0;
    if steps <= 0.0 {
        return None;
    }
    let most = now
        .iter()
        .map(|(id, time)| time.saturating_sub(before.get(id).copied().unwrap_or(0)))
        .max()?;
    Some((most as f64 / steps * 100.0).min(100.0) as f32)
}

/// Follows the threads of one process between readings.
pub struct ThreadLoad {
    pid: u32,
    at: Instant,
    times: Option<ThreadTimes>,
}

impl ThreadLoad {
    pub fn new(pid: u32) -> Self {
        Self {
            pid,
            at: Instant::now(),
            times: thread_times(pid),
        }
    }

    /// The busiest thread's load since the previous call, or since `new` the first time.
    pub fn busiest_percent(&mut self) -> Option<f32> {
        let now = thread_times(self.pid);
        let elapsed = self.at.elapsed();
        self.at = Instant::now();
        let before = std::mem::replace(&mut self.times, now);
        busiest_share(&before?, self.times.as_ref()?, elapsed)
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn thread_times(pid: u32) -> Option<ThreadTimes> {
    use std::mem::size_of;
    use windows_sys::Wdk::System::SystemInformation::{
        NtQuerySystemInformation, SystemProcessInformation,
    };
    use windows_sys::Win32::Foundation::STATUS_INFO_LENGTH_MISMATCH;
    use windows_sys::Win32::System::WindowsProgramming::{
        SYSTEM_PROCESS_INFORMATION, SYSTEM_THREAD_INFORMATION,
    };

    const ATTEMPTS: usize = 4;
    /// Room for threads that start between being told the size and asking again.
    const SPARE_WORDS: usize = 16 * 1024;

    // Whole 64-bit words keep the records inside correctly aligned.
    let mut buffer = vec![0u64; 64 * 1024];
    let mut length = 0u32;
    let mut filled = false;
    for _ in 0..ATTEMPTS {
        // SAFETY: the buffer is writable for exactly the size passed along with it.
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * size_of::<u64>()) as u32,
                &mut length,
            )
        };
        if status >= 0 {
            filled = true;
            break;
        }
        if status != STATUS_INFO_LENGTH_MISMATCH {
            return None;
        }
        buffer.resize(length as usize / size_of::<u64>() + SPARE_WORDS, 0);
    }
    let length = (length as usize).min(buffer.len() * size_of::<u64>());
    if !filled {
        return None;
    }

    let start = buffer.as_ptr().cast::<u8>();
    let mut offset = 0usize;
    loop {
        let threads_at = offset + size_of::<SYSTEM_PROCESS_INFORMATION>();
        if threads_at > length {
            return None;
        }
        // SAFETY: the record lies within the filled part of the buffer, as checked above. Windows
        // aligns records to 8 bytes, like the buffer, and all-integer fields accept any bytes.
        let process = unsafe { &*start.add(offset).cast::<SYSTEM_PROCESS_INFORMATION>() };
        if process.UniqueProcessId as usize == pid as usize {
            let count = process.NumberOfThreads as usize;
            if threads_at + count * size_of::<SYSTEM_THREAD_INFORMATION>() > length {
                return None;
            }
            // SAFETY: Windows stores `NumberOfThreads` thread records right behind their process;
            // the check above keeps them inside the buffer.
            let threads = unsafe {
                std::slice::from_raw_parts(
                    start.add(threads_at).cast::<SYSTEM_THREAD_INFORMATION>(),
                    count,
                )
            };
            return Some(
                threads
                    .iter()
                    .map(|thread| {
                        // Reserved1 holds the kernel, user and creation times.
                        let [kernel, user, _] = thread.Reserved1;
                        let used = kernel.saturating_add(user).max(0) as u64;
                        (thread.ClientId.UniqueThread as usize as u32, used)
                    })
                    .collect(),
            );
        }
        if process.NextEntryOffset == 0 {
            return None;
        }
        offset += process.NextEntryOffset as usize;
    }
}

#[cfg(not(windows))]
fn thread_times(_pid: u32) -> Option<ThreadTimes> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_busiest_thread_not_the_sum() {
        let second = Duration::from_secs(1);
        let before = ThreadTimes::from([(1, 1_000_000), (2, 5_000_000)]);
        // Thread 1 worked 0.9 s of this second, thread 2 half of it, thread 3 has just started.
        let now = ThreadTimes::from([(1, 10_000_000), (2, 10_000_000), (3, 1_000_000)]);
        assert_eq!(busiest_share(&before, &now, second), Some(90.0));
        // A reused thread id can go backwards.
        let reused = ThreadTimes::from([(1, 0)]);
        assert_eq!(busiest_share(&before, &reused, second), Some(0.0));
        assert_eq!(busiest_share(&before, &ThreadTimes::new(), second), None);
        assert_eq!(busiest_share(&before, &now, Duration::ZERO), None);
    }

    #[cfg(windows)]
    #[test]
    fn sees_a_thread_that_never_rests() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;

        let stop = Arc::new(AtomicBool::new(false));
        let worker = std::thread::spawn({
            let stop = Arc::clone(&stop);
            move || while !stop.load(Ordering::Relaxed) {}
        });
        let mut load = ThreadLoad::new(std::process::id());
        std::thread::sleep(Duration::from_millis(600));
        let busiest = load.busiest_percent();
        stop.store(true, Ordering::Relaxed);
        worker.join().expect("worker ends");
        // Other programs may take their share of the core, so leave some room.
        assert!(busiest.is_some_and(|percent| percent > 50.0), "{busiest:?}");

        assert_eq!(ThreadLoad::new(u32::MAX).busiest_percent(), None);
    }
}
