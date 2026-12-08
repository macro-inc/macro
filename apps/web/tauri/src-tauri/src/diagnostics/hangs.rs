//! Main-thread hangs: times when the app's UI thread answered nothing for
//! seconds. On iOS that thread also carries every WebView IPC request and
//! response, so a hang there freezes the page even when its JavaScript is idle.
//! A watchdog thread (`ios.rs`) measures them and samples the stuck stack; the
//! frontend takes them with `take_main_thread_hangs` and sends them to PostHog.

use std::collections::VecDeque;
use std::time::Duration;

use serde::Serialize;

#[cfg(target_os = "ios")]
mod ios;
#[cfg(test)]
mod test;

#[cfg(target_os = "ios")]
pub use ios::start_watchdog;

/// A hang shorter than this is not reported.
pub const HANG_THRESHOLD: Duration = Duration::from_secs(2);
/// While a hang lasts, the stack is sampled again this often; the report keeps
/// the first and the last sample.
pub const RESAMPLE_INTERVAL: Duration = Duration::from_secs(4);
/// A wait that overshoots its timeout by this much means the whole process was
/// suspended (backgrounded), not that the main thread was busy.
pub const SUSPENSION_SLACK: Duration = Duration::from_secs(1);
/// Reports kept until the frontend takes them.
const CAPACITY: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct MainThreadHang {
    /// Wall-clock start, in milliseconds since the epoch.
    #[cfg_attr(test, specta(type = specta_typescript::Number))]
    pub started_at_ms: u64,
    #[cfg_attr(test, specta(type = specta_typescript::Number))]
    pub duration_ms: u64,
    /// The main thread's stack when the hang crossed the threshold, innermost
    /// frame first, as `image+0xoffset` with the nearest symbol when the
    /// image exports one. Code locations only, never data.
    pub stack: Vec<String>,
    /// The last later sample, when the stack had moved on.
    pub later_stack: Option<Vec<String>>,
}

/// What the watchdog should do after one wait for the main thread's answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    Sample,
}

/// One ping's measurement. Pure, so the timing rules are testable off-device.
#[derive(Debug, Default)]
pub struct HangWatch {
    blocked: Duration,
    next_sample: Option<Duration>,
    suspended: bool,
}

impl HangWatch {
    /// Account one wait of `elapsed` that was meant to last at most `timeout`.
    pub fn waited(&mut self, elapsed: Duration, timeout: Duration) -> Step {
        if elapsed > timeout + SUSPENSION_SLACK {
            // The process was frozen; this ping measures nothing.
            self.suspended = true;
        }
        if self.suspended {
            return Step::Wait;
        }
        self.blocked += elapsed;
        let due = self.next_sample.unwrap_or(HANG_THRESHOLD);
        if self.blocked < due {
            return Step::Wait;
        }
        self.next_sample = Some(self.blocked + RESAMPLE_INTERVAL);
        Step::Sample
    }

    /// How long the main thread was blocked, if long enough to report.
    pub fn hang(&self) -> Option<Duration> {
        (!self.suspended && self.blocked >= HANG_THRESHOLD).then_some(self.blocked)
    }
}

/// The first sample, and the latest one that differs from it. Kept raw while
/// the hang lasts, so nothing that could wait on the main thread runs then.
#[derive(Debug)]
pub struct Samples<T> {
    first: Option<T>,
    later: Option<T>,
}

impl<T> Default for Samples<T> {
    fn default() -> Self {
        Self {
            first: None,
            later: None,
        }
    }
}

impl<T: PartialEq> Samples<T> {
    pub fn push(&mut self, stack: T) {
        match &self.first {
            None => self.first = Some(stack),
            Some(first) if *first == stack => self.later = None,
            Some(_) => self.later = Some(stack),
        }
    }

    pub fn into_hang(
        self,
        started_at_ms: u64,
        duration: Duration,
        describe: impl Fn(T) -> Vec<String>,
    ) -> MainThreadHang {
        MainThreadHang {
            started_at_ms,
            duration_ms: duration.as_millis() as u64,
            stack: self.first.map(&describe).unwrap_or_default(),
            later_stack: self.later.map(&describe),
        }
    }
}

#[derive(Default)]
pub struct HangBuffer {
    hangs: VecDeque<MainThreadHang>,
}

impl HangBuffer {
    pub fn push(&mut self, hang: MainThreadHang) {
        if self.hangs.len() == CAPACITY {
            self.hangs.pop_front();
        }
        self.hangs.push_back(hang);
    }

    pub fn take(&mut self) -> Vec<MainThreadHang> {
        self.hangs.drain(..).collect()
    }
}
