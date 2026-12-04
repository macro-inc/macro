//! Best-effort discovery of the harness child process, for display.
//!
//! The ACP SDK spawns the harness inside its connection and keeps the child
//! handle to itself, so the only way to name its pid is to look at this
//! process's own children. Display-only: `None` here says nothing reliable
//! about whether a harness is running.

use std::process::Stdio;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[cfg(test)]
mod test;

/// A direct child of this process: pid and command basename.
pub(crate) type Child = (u32, String);

/// Pids of the helpers this process started for itself that have not exited:
/// the browser opener runs as `macrod --open-url` until the browser has
/// started. Named like this process, a helper could otherwise be taken for a
/// harness that is this program too (a native herdr agent), or for the only
/// child.
static HELPERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// The pid and name of the spawned harness process, when one can be found.
pub(crate) fn harness_child(harness_command: &str) -> Option<Child> {
    pick(own_children()?, harness_command)
}

/// Leaves `helper`, a child this process started for itself, out of
/// [`harness_child`] while it runs, and reaps it on a thread of its own once
/// it exits, so it is never left behind as an exited child. Returns that
/// thread.
pub(crate) fn track_helper(mut helper: std::process::Child) -> std::thread::JoinHandle<()> {
    let pid = helper.id();
    helpers().push(pid);
    std::thread::spawn(move || {
        // Wait for the exit without reaping: an exited child keeps its pid
        // until it is reaped, so no new process can be left out under it.
        #[cfg(unix)]
        let _exited = rustix::process::waitid(
            rustix::process::WaitId::Pid(rustix::process::Pid::from_child(&helper)),
            rustix::process::WaitIdOptions::EXITED | rustix::process::WaitIdOptions::NOWAIT,
        );
        helpers().retain(|running| *running != pid);
        let _reaped = helper.wait();
    })
}

fn helpers() -> MutexGuard<'static, Vec<u32>> {
    HELPERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// This process's live direct children, as `ps` lists them, without its own
/// helpers.
fn own_children() -> Option<Vec<Child>> {
    // Read before listing: a helper running when `ps` lists it is in here even
    // if it exits before the table is read.
    let mut skipped = helpers().clone();
    let ps = std::process::Command::new("ps")
        .args(["-axo", "pid=,ppid=,stat=,comm="])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    skipped.push(ps.id());
    let output = ps.wait_with_output().ok()?;
    let table = String::from_utf8_lossy(&output.stdout);
    Some(children(&table, std::process::id(), &skipped))
}

/// Live direct children of `parent` in a `ps -axo pid=,ppid=,stat=,comm=`
/// table. Left out, since any would keep a harness running under another name
/// (`python`, `node`) from being the only child: the `skipped` pids (the `ps`
/// that printed the table, and `parent`'s own helpers) and exited children not
/// yet reaped (state `Z`).
fn children(table: &str, parent: u32, skipped: &[u32]) -> Vec<Child> {
    table
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let pid: u32 = fields.next()?.parse().ok()?;
            let ppid: u32 = fields.next()?.parse().ok()?;
            let exited = fields.next()?.starts_with('Z');
            // The command may itself contain spaces; the rest of the row is it.
            let command = fields.collect::<Vec<_>>().join(" ");
            (ppid == parent && !skipped.contains(&pid) && !exited && !command.is_empty())
                .then(|| (pid, basename(&command)))
        })
        .collect()
}

/// Which child is the harness: the one named like the configured command, or
/// the only child there is - wrapper launchers (`npx`, `uvx`) run the agent
/// under another name, and with one child there is nothing else it could be.
fn pick(children: Vec<Child>, harness_command: &str) -> Option<Child> {
    let target = basename(harness_command);
    if let Some(found) = children.iter().find(|(_, name)| *name == target) {
        return Some(found.clone());
    }
    if children.len() == 1 {
        return children.into_iter().next();
    }
    None
}

/// The last path component, or the whole string when it has none.
fn basename(command: &str) -> String {
    std::path::Path::new(command)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| command.to_owned())
}
