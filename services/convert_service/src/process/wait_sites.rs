//! Where a conversion child is waiting, read from `/proc` before it is killed
//! at its timeout, so a hang's log says what LibreOffice was blocked on.

use std::{collections::BTreeMap, path::Path};

use nix::unistd::Pid;

/// One line naming the threads of `pid`, grouped by thread name, kernel wait
/// channel and the system call each is blocked in.
///
/// The system call (the number from `/proc/<tid>/syscall`, or `running`)
/// covers kernels whose wait channel reads `0` for sleeping threads. The
/// kernel stack is left out: it needs `CAP_SYS_ADMIN`, which the service's
/// containers don't have.
pub(crate) fn describe(pid: Pid) -> String {
    let Ok(tasks) = std::fs::read_dir(Path::new("/proc").join(pid.to_string()).join("task")) else {
        return "process gone".to_string();
    };

    let mut threads = BTreeMap::<(String, String, String), usize>::new();
    for task in tasks.flatten() {
        let read = |name: &str| std::fs::read_to_string(task.path().join(name)).ok();
        let name = read("comm").map_or_else(|| "?".to_string(), |text| text.trim().to_string());
        let wchan = read("wchan").map_or_else(|| "?".to_string(), |text| text.trim().to_string());
        let syscall = read("syscall")
            .and_then(|text| text.split_whitespace().next().map(str::to_string))
            .unwrap_or_else(|| "?".to_string());
        *threads.entry((name, wchan, syscall)).or_default() += 1;
    }

    threads
        .into_iter()
        .map(|((name, wchan, syscall), count)| {
            format!("{name} wchan={wchan} syscall={syscall} x{count}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}
