//! Single-use bubblewrap sandboxes for code-execution programs: the
//! code-execution service's launcher. Each sandbox runs as its own host uid
//! in new user, mount, pid, net, ipc, uts and cgroup namespaces, with no
//! capabilities, Docker's default seccomp filter, Landlock, a read-only root
//! and a size-capped scratch tmpfs, inside its own cgroup v2 child. Linux
//! only; see `AGENTS.md`.
#![deny(missing_docs)]

pub mod bwrap;
pub mod capacity;
#[cfg(target_os = "linux")]
pub mod cgroup;
pub mod closure;
#[cfg(target_os = "linux")]
pub mod confine;
#[cfg(target_os = "linux")]
pub mod egress;
#[cfg(target_os = "linux")]
pub mod init;
#[cfg(target_os = "linux")]
pub mod launcher;
#[cfg(target_os = "linux")]
pub mod seccomp;
#[cfg(target_os = "linux")]
pub mod spawn;
#[cfg(target_os = "linux")]
pub mod spawner;
