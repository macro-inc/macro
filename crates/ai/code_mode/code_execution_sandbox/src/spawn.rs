//! Starting one bwrap: the host identity it runs as, its cgroup, its
//! seccomp program and init's status pipe.
//!
//! A sandbox with a uid slot is started by the spawner (`spawner`), the
//! only process with `CAP_SETUID`/`CAP_SETGID`: the service sends it the
//! slot, bwrap's arguments and the fds, and gets back a pidfd. Without a
//! slot (tests outside the container) the service starts bwrap itself, as
//! its own uid. Either way, between fork and exec the child joins its
//! cgroup, puts the seccomp program on fd 4 and the status pipe on fd 3,
//! (with a slot) takes its uid and gid with no supplementary groups, drops
//! every capability and sets no-new-privs. bwrap then starts unprivileged,
//! in a user namespace of its own.

use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::sync::{Arc, Mutex, OnceLock};

use tokio::io::unix::AsyncFd;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, BufReader};

use crate::bwrap::{Plan, SECCOMP_FD, STATUS_FD};
use crate::cgroup::{SandboxCgroup, join};
use crate::init::Status;
use crate::seccomp::SeccompFilter;

/// First host uid (and gid) of the sandbox slots; slot `n` is `BASE + n`.
pub const SLOT_BASE: u32 = 200_000;
/// How many sandboxes may exist at once, each with a uid of its own.
pub const SLOTS: u32 = 64;

/// Host uids for sandboxes, one per live sandbox, so no sandbox can signal,
/// trace or read another's processes, or the service's.
#[derive(Debug)]
pub struct UidSlots {
    free: Arc<Mutex<Vec<u32>>>,
}

impl UidSlots {
    /// `count` slots from `base`.
    pub fn new(base: u32, count: u32) -> Self {
        // Taken from the end: lowest uid first.
        let free = (base..base + count).rev().collect();
        Self {
            free: Arc::new(Mutex::new(free)),
        }
    }

    /// A free slot, or `None` when every slot is in use.
    pub fn take(&self) -> Option<Slot> {
        let uid = self.free.lock().ok()?.pop()?;
        Some(Slot {
            uid,
            free: Arc::clone(&self.free),
        })
    }

    /// Slots not in use.
    pub fn available(&self) -> usize {
        self.free.lock().map_or(0, |free| free.len())
    }
}

/// One sandbox's host uid and gid, free again when dropped.
#[derive(Debug)]
pub struct Slot {
    uid: u32,
    free: Arc<Mutex<Vec<u32>>>,
}

impl Slot {
    /// The host uid (and gid).
    pub fn uid(&self) -> u32 {
        self.uid
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Ok(mut free) = self.free.lock() {
            free.push(self.uid);
        }
    }
}

/// A running bwrap and init's status lines.
pub(crate) struct Spawned {
    pub(crate) process: Process,
    pub(crate) status: StatusLines,
}

/// A running bwrap: its stdio, and a way to kill it and see it end.
pub(crate) struct Process {
    handle: Handle,
    pub(crate) stdin: Option<Box<dyn AsyncWrite + Send + Unpin>>,
    pub(crate) stdout: Option<Box<dyn AsyncRead + Send + Unpin>>,
    pub(crate) stderr: Option<Box<dyn AsyncRead + Send + Unpin>>,
}

enum Handle {
    /// Started here (no slot); killed on drop.
    Direct(tokio::process::Child),
    /// Started by the spawner, which reaps it: its pidfd turns readable
    /// when it has exited.
    Spawner(AsyncFd<OwnedFd>),
}

impl Process {
    /// Send it SIGKILL.
    pub(crate) fn start_kill(&mut self) {
        match &mut self.handle {
            Handle::Direct(child) => {
                let _ = child.start_kill();
            }
            Handle::Spawner(pidfd) => {
                let _ = rustix::process::pidfd_send_signal(
                    pidfd.get_ref(),
                    rustix::process::Signal::KILL,
                );
            }
        }
    }

    /// Wait until it has exited.
    pub(crate) async fn wait(&mut self) {
        match &mut self.handle {
            Handle::Direct(child) => {
                let _ = child.wait().await;
            }
            Handle::Spawner(pidfd) => {
                let _ = pidfd.readable().await;
            }
        }
    }

    /// Whether it is still running.
    pub(crate) fn running(&mut self) -> bool {
        match &mut self.handle {
            Handle::Direct(child) => matches!(child.try_wait(), Ok(None)),
            Handle::Spawner(pidfd) => {
                let mut polled = [rustix::event::PollFd::new(
                    pidfd.get_ref(),
                    rustix::event::PollFlags::IN,
                )];
                matches!(
                    rustix::event::poll(
                        &mut polled,
                        Some(&rustix::time::Timespec {
                            tv_sec: 0,
                            tv_nsec: 0
                        })
                    ),
                    Ok(0)
                )
            }
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // As `kill_on_drop` does for a direct child.
        if let Handle::Spawner(pidfd) = &self.handle {
            let _ =
                rustix::process::pidfd_send_signal(pidfd.get_ref(), rustix::process::Signal::KILL);
        }
    }
}

/// The spawner's socket ([`crate::spawner::SPAWNER_FD`]), one request at a time.
pub struct SpawnerClient {
    socket: std::sync::Mutex<OwnedFd>,
}

static SPAWNER: OnceLock<Option<Arc<SpawnerClient>>> = OnceLock::new();

/// Take the spawner's socket, when this process was started by the spawner
/// (fd [`crate::spawner::SPAWNER_FD`] is a `SOCK_SEQPACKET` socket whose
/// peer is this process's parent), and mark it close-on-exec so no child
/// inherits it. Call it first thing in `main`, before anything starts a
/// process; later calls return the same.
pub fn claim_spawner() -> Option<Arc<SpawnerClient>> {
    SPAWNER
        .get_or_init(|| {
            let fd = crate::spawner::SPAWNER_FD;
            // SAFETY: fcntl(F_GETFD) only asks whether the fd is open.
            if unsafe { libc::fcntl(fd, libc::F_GETFD) } < 0 {
                return None;
            }
            // SAFETY: the fd is open; borrowed only for the checks below.
            let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
            let is_spawner = rustix::net::sockopt::socket_type(borrowed)
                .is_ok_and(|kind| kind == rustix::net::SocketType::SEQPACKET)
                && rustix::net::sockopt::socket_peercred(borrowed)
                    .is_ok_and(|peer| Some(peer.pid) == rustix::process::getppid());
            if !is_spawner {
                return None;
            }
            // SAFETY: the fd is open and nothing else in this process owns it.
            let socket = unsafe { OwnedFd::from_raw_fd(fd) };
            rustix::io::fcntl_setfd(&socket, rustix::io::FdFlags::CLOEXEC).ok()?;
            Some(Arc::new(SpawnerClient {
                socket: std::sync::Mutex::new(socket),
            }))
        })
        .clone()
}

impl SpawnerClient {
    /// Ask the spawner for a bwrap as `uid` with `argv` and `fds` (stdin,
    /// stdout, stderr, `cgroup.procs`, the seccomp program, init's status
    /// pipe); its pidfd. Blocks for one fork and exec.
    fn spawn(
        &self,
        uid: u32,
        argv: &[std::ffi::OsString],
        fds: &[OwnedFd; crate::spawner::REQUEST_FDS],
    ) -> std::io::Result<OwnedFd> {
        let request = crate::spawner::encode(uid, argv);
        let socket = self
            .socket
            .lock()
            .map_err(|_| std::io::Error::other("the spawner's socket lock is poisoned"))?;
        let borrowed: Vec<BorrowedFd<'_>> = fds.iter().map(AsFd::as_fd).collect();
        let mut space =
            [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(crate::spawner::REQUEST_FDS))];
        let mut control = rustix::net::SendAncillaryBuffer::new(&mut space);
        control.push(rustix::net::SendAncillaryMessage::ScmRights(&borrowed));
        rustix::net::sendmsg(
            &*socket,
            &[std::io::IoSlice::new(&request)],
            &mut control,
            rustix::net::SendFlags::empty(),
        )?;
        let mut answer = [0u8; 4096];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = rustix::net::RecvAncillaryBuffer::new(&mut space);
        let received = rustix::net::recvmsg(
            &*socket,
            &mut [std::io::IoSliceMut::new(&mut answer)],
            &mut control,
            rustix::net::RecvFlags::CMSG_CLOEXEC,
        )?;
        let mut pidfds = Vec::new();
        for message in control.drain() {
            if let rustix::net::RecvAncillaryMessage::ScmRights(fds) = message {
                pidfds.extend(fds);
            }
        }
        let text = &answer[..received.bytes];
        match (text, pidfds.pop()) {
            (b"ok", Some(pidfd)) => Ok(pidfd),
            (b"", None) => Err(std::io::Error::other("the spawner is gone")),
            _ => Err(std::io::Error::other(format!(
                "the spawner refused: {}",
                String::from_utf8_lossy(text)
            ))),
        }
    }
}

/// Init's status pipe, one [`Status`] per line.
pub(crate) struct StatusLines {
    lines: tokio::io::Lines<BufReader<tokio::net::unix::pipe::Receiver>>,
}

impl StatusLines {
    /// The next status, or `None` once init is gone. A line that isn't a
    /// status (init never writes one) ends the stream too.
    pub(crate) async fn next(&mut self) -> Option<Status> {
        let line = self.lines.next_line().await.ok()??;
        serde_json::from_str(&line).ok()
    }
}

/// `capset(2)`'s header and data, version 3 (two 32-bit words per set).
#[repr(C)]
struct CapHeader {
    version: u32,
    pid: libc::c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CapData {
    effective: u32,
    permitted: u32,
    inheritable: u32,
}
const CAPABILITY_VERSION_3: u32 = 0x2008_0522;

/// Duplicate `fd` above the standard and target fds, close-on-exec.
fn lift(fd: RawFd) -> std::io::Result<RawFd> {
    // SAFETY: fcntl(F_DUPFD_CLOEXEC) on an fd we hold.
    let lifted = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 10) };
    if lifted < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(lifted)
}

fn check(result: libc::c_int) -> std::io::Result<()> {
    if result != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Start `plan`'s bwrap in `cgroup`: as `slot`'s uid through the spawner
/// when given (the service always gives one), else as this process's own
/// uid (tests outside the container).
pub(crate) async fn spawn(
    plan: &Plan,
    seccomp: &SeccompFilter,
    cgroup: &SandboxCgroup,
    slot: Option<&Slot>,
) -> std::io::Result<Spawned> {
    let program = seccomp.memfd()?;
    let procs = cgroup.procs()?;
    let (status_read, status_write) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC)?;
    let process = match slot {
        Some(slot) => {
            let spawner = claim_spawner().ok_or_else(|| {
                std::io::Error::other(
                    "no sandbox spawner: start the service through its entrypoint",
                )
            })?;
            if plan.bwrap != std::path::Path::new(crate::spawner::BWRAP) {
                return Err(std::io::Error::other(format!(
                    "the spawner starts only {}",
                    crate::spawner::BWRAP
                )));
            }
            let pipe = || rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC);
            let (stdin_read, stdin_write) = pipe()?;
            let (stdout_read, stdout_write) = pipe()?;
            let (stderr_read, stderr_write) = pipe()?;
            let fds = [
                stdin_read,
                stdout_write,
                stderr_write,
                procs,
                program,
                status_write,
            ];
            let (uid, argv) = (slot.uid(), plan.argv());
            let pidfd = tokio::task::spawn_blocking(move || spawner.spawn(uid, &argv, &fds))
                .await
                .map_err(std::io::Error::other)??;
            Process {
                handle: Handle::Spawner(
                    // SAFETY: the `OwnedFd` is open and owned by the `AsyncFd` for
                    // its whole life; its raw fd never changes.
                    unsafe {
                        AsyncFd::register_with_interest(pidfd, tokio::io::Interest::READABLE)
                    }
                    .map_err(|error| error.into_parts().1)?,
                ),
                stdin: Some(Box::new(tokio::net::unix::pipe::Sender::from_owned_fd(
                    stdin_write,
                )?)),
                stdout: Some(Box::new(tokio::net::unix::pipe::Receiver::from_owned_fd(
                    stdout_read,
                )?)),
                stderr: Some(Box::new(tokio::net::unix::pipe::Receiver::from_owned_fd(
                    stderr_read,
                )?)),
            }
        }
        None => {
            let mut command = tokio::process::Command::new(&plan.bwrap);
            command
                .args(plan.argv())
                .env_clear()
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .kill_on_drop(true);
            let fds: [OwnedFd; 3] = [procs, program, status_write];
            // SAFETY: the closure makes only async-signal-safe calls (raw
            // syscalls and their libc wrappers) and allocates nothing.
            unsafe {
                command.pre_exec(move || {
                    let [procs, program, status] = &fds;
                    join(procs)?;
                    let program = lift(program.as_raw_fd())?;
                    let status = lift(status.as_raw_fd())?;
                    if libc::dup2(program, SECCOMP_FD) < 0 || libc::dup2(status, STATUS_FD) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    check(libc::prctl(
                        libc::PR_CAP_AMBIENT,
                        libc::PR_CAP_AMBIENT_CLEAR_ALL,
                        0,
                        0,
                        0,
                    ))?;
                    let header = CapHeader {
                        version: CAPABILITY_VERSION_3,
                        pid: 0,
                    };
                    let none = [CapData {
                        effective: 0,
                        permitted: 0,
                        inheritable: 0,
                    }; 2];
                    if libc::syscall(libc::SYS_capset, &header as *const CapHeader, none.as_ptr())
                        != 0
                    {
                        return Err(std::io::Error::last_os_error());
                    }
                    check(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0))?;
                    Ok(())
                });
            }
            let mut child = command.spawn()?;
            // The closure, and with it the child's ends of the pipe, goes
            // now, so the status stream ends when init does.
            drop(command);
            let stdin = child
                .stdin
                .take()
                .map(|io| Box::new(io) as Box<dyn AsyncWrite + Send + Unpin>);
            let stdout = child
                .stdout
                .take()
                .map(|io| Box::new(io) as Box<dyn AsyncRead + Send + Unpin>);
            let stderr = child
                .stderr
                .take()
                .map(|io| Box::new(io) as Box<dyn AsyncRead + Send + Unpin>);
            Process {
                handle: Handle::Direct(child),
                stdin,
                stdout,
                stderr,
            }
        }
    };
    let receiver = tokio::net::unix::pipe::Receiver::from_owned_fd(status_read)?;
    Ok(Spawned {
        process,
        status: StatusLines {
            lines: BufReader::new(receiver).lines(),
        },
    })
}

/// Whether this process may give sandboxes uids of their own (it holds
/// `CAP_SETUID` and `CAP_SETGID`, as the service does under its entrypoint).
pub fn can_switch_uid() -> bool {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return false;
    };
    status
        .lines()
        .find_map(|line| line.strip_prefix("CapEff:"))
        .and_then(|hex| u64::from_str_radix(hex.trim(), 16).ok())
        .is_some_and(|effective| {
            let setgid = 1 << 6;
            let setuid = 1 << 7;
            effective & setuid != 0 && effective & setgid != 0
        })
}

#[cfg(test)]
mod test;
