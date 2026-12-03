//! Where a conversion child is waiting, read from `/proc` before it is killed
//! at its timeout, so a hang's log says what LibreOffice was blocked on.

use std::{collections::BTreeMap, path::Path};

use nix::unistd::Pid;

/// One line naming the threads of `pid`, grouped by thread name and kernel
/// wait channel (`0` for a running thread), then the kernel stack of its main
/// thread, which the kernel shows only to a process with `CAP_SYS_ADMIN`.
pub(crate) fn describe(pid: Pid) -> String {
    let process = Path::new("/proc").join(pid.to_string());
    let Ok(tasks) = std::fs::read_dir(process.join("task")) else {
        return "process gone".to_string();
    };

    let mut threads = BTreeMap::<(String, String), usize>::new();
    for task in tasks.flatten() {
        let read = |name: &str| {
            std::fs::read_to_string(task.path().join(name))
                .map(|text| text.trim().to_string())
                .unwrap_or_else(|_| "?".to_string())
        };
        *threads.entry((read("comm"), read("wchan"))).or_default() += 1;
    }

    let threads = threads
        .into_iter()
        .map(|((name, wchan), count)| format!("{name} {wchan} x{count}"))
        .collect::<Vec<_>>()
        .join(", ");
    let stack = std::fs::read_to_string(process.join("stack"))
        .map(|frames| {
            frames
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>()
                .join(" < ")
        })
        .unwrap_or_else(|e| format!("unavailable ({})", e.kind()));

    format!("threads: {threads}; main thread kernel stack: {stack}")
}
