//! How a Deno child ended and what it used, for its run's last frame.
//!
//! A child that dies without a terminal frame (V8 aborting on its heap limit,
//! the kernel killing it, a crash) otherwise leaves only "Deno exited without
//! a result". Its exit code or signal, CPU time and peak memory tell those
//! apart. The direct launcher samples procfs; the caller records the usage
//! on its process span.

use nom::Parser as _;
use nom::bytes::complete::tag;
use nom::character::complete::{space0, space1, u64 as number};
use std::os::unix::process::ExitStatusExt as _;
use std::path::PathBuf;
use std::process::ExitStatus;
use std::time::Duration;

use code_execution_environment_core::ProcessUsage;

#[cfg(test)]
mod test;

/// How often a running child's memory is read. Its peak is gone once it
/// exits, so the last reading before it dies is the one that counts.
pub(super) const SAMPLE_INTERVAL: Duration = Duration::from_millis(250);

/// Linux reports procfs times in `USER_HZ`, 100 on every architecture.
const CLOCK_TICKS_PER_SECOND: u64 = 100;

/// What procfs last showed of a running child. Peak memory disappears with
/// the child's memory before its pipes close, so it is sampled while the
/// child runs; CPU time stays readable until the child is reaped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Sampled {
    /// User plus system CPU time.
    pub(super) cpu: Option<Duration>,
    /// Peak resident set size (`VmHWM`), in KiB.
    pub(super) peak_rss_kib: Option<u64>,
}

impl Sampled {
    /// Read the child's procfs entries, keeping the last value of each that
    /// is still there.
    pub(super) fn sample(&mut self, pid: u32) {
        // procfs reads are served from memory, so a plain read never waits
        // for long, and the child's pipes keep being polled between samples.
        let directory = proc_dir(pid);
        if let Ok(stat) = std::fs::read_to_string(directory.join("stat"))
            && let Some(ticks) = cpu_ticks(&stat)
        {
            self.cpu = Some(Duration::from_millis(
                ticks.saturating_mul(1000) / CLOCK_TICKS_PER_SECOND,
            ));
        }
        if let Ok(status) = std::fs::read_to_string(directory.join("status"))
            && let Some(kib) = peak_rss_kib(&status)
        {
            self.peak_rss_kib = Some(kib);
        }
    }
}

/// User plus system CPU time, in clock ticks, from `/proc/<pid>/stat`.
///
/// The command name in parentheses is the one field written unescaped, so it
/// may hold spaces and parentheses itself; it ends at the last `") "`, which
/// only a search from the end finds. Every field after it is a number or the
/// one-letter state.
fn cpu_ticks(stat: &str) -> Option<u64> {
    let fields = stat.get(stat.rfind(") ")? + 2..)?;
    // state, ppid, pgrp, session, tty_nr, tpgid, flags, minflt, cminflt,
    // majflt, cmajflt; then utime and stime.
    let skipped = (nom::bytes::complete::is_not(" "), space1);
    let (_, (_, utime, _, stime)) = (
        nom::multi::count(skipped, 11),
        number::<&str, nom::error::Error<&str>>,
        space1,
        number,
    )
        .parse(fields)
        .ok()?;
    utime.checked_add(stime)
}

/// `VmHWM` from `/proc/<pid>/status`, in KiB; gone once the child's memory is.
fn peak_rss_kib(status: &str) -> Option<u64> {
    status.lines().find_map(|line| {
        let (_, (_, _, kib, _, _)) = (
            tag::<&str, &str, nom::error::Error<&str>>("VmHWM:"),
            space0,
            number,
            space1,
            tag("kB"),
        )
            .parse(line)
            .ok()?;
        Some(kib)
    })
}

/// The procfs directory of `pid`.
fn proc_dir(pid: u32) -> PathBuf {
    PathBuf::from(format!("/proc/{pid}"))
}

/// Whole milliseconds, saturating.
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// How a child ended and what it used: `wall` from spawn to exit, `killed`
/// when its launcher killed it (deadline, cancellation, a protocol error),
/// when its status says nothing about the program.
pub(super) fn usage(
    status: ExitStatus,
    wall: Duration,
    sampled: Sampled,
    killed: bool,
) -> ProcessUsage {
    ProcessUsage {
        exit_code: status.code(),
        signal: status.signal(),
        wall_ms: millis(wall),
        cpu_ms: sampled.cpu.map(millis),
        peak_memory_bytes: sampled.peak_rss_kib.map(|kib| kib.saturating_mul(1024)),
        killed,
        warm: None,
    }
}

/// Warn when a child, on its own, did not end the way a finished program
/// does: exit code 0 after its terminal frame (`answered`). A killed one's
/// outcome already says why, and so does one that ran out of memory: that
/// is the program's own doing, recorded on its span, not a fault.
pub(super) fn warn_if_abnormal(usage: &ProcessUsage, answered: bool, out_of_memory: bool) {
    if !usage.killed
        && !out_of_memory
        && (usage.signal.is_some() || usage.exit_code != Some(0) || !answered)
    {
        tracing::warn!(
            process.exit_code = usage.exit_code,
            process.signal = usage.signal,
            process.wall_ms = usage.wall_ms,
            process.cpu_ms = usage.cpu_ms,
            process.peak_rss_kib = usage.peak_memory_bytes.map(|bytes| bytes / 1024),
            answered,
            "Deno child ended abnormally"
        );
    }
}
