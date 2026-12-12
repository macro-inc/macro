//! The sandbox spawner: the only process in the service's container that
//! holds a capability.
//!
//! The entrypoint execs it as PID 1, uid 10001, with only `CAP_SETUID` and
//! `CAP_SETGID` and no-new-privs. It makes itself undumpable (so the
//! service, the same uid, can't ptrace it or read its memory), installs
//! [`UidGuard`](crate::confine::UidGuard), then starts the service with no
//! capabilities at all, holding one end of a `SOCK_SEQPACKET` socket pair
//! at fd [`SPAWNER_FD`]. From then on it does three things only:
//!
//! - **Spawns bwrap.** A request is a slot's uid and bwrap's arguments,
//!   with six fds (bwrap's stdin, stdout and stderr, the sandbox cgroup's
//!   `cgroup.procs`, the seccomp program, init's status pipe). The child
//!   joins that cgroup, puts the fds in place, takes the slot's uid and gid
//!   with no groups, drops every capability and execs
//!   [`BWRAP`] with an empty environment. The reply is a pidfd for it,
//!   or why it failed. It never writes an id map and never runs anything
//!   but bwrap; [`decode`] and [`check_procs`] refuse any other uid or fd.
//! - **Reaps** every child, sandboxes' orphans included, as PID 1 must.
//! - **Forwards** termination signals to the service, and exits with its
//!   status when it exits.
//!
//! It is single-threaded and blocking: one request at a time.

use std::ffi::{CString, OsString};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;

use crate::bwrap::{SECCOMP_FD, STATUS_FD};
use crate::spawn::{SLOT_BASE, SLOTS};

/// The fd the service holds its end of the spawner's socket at.
pub const SPAWNER_FD: RawFd = 3;
/// The one program the spawner starts.
pub const BWRAP: &str = "/usr/bin/bwrap";
/// Largest request: bwrap's arguments (the sandbox's binds and its Deno
/// argv) are a few kilobytes.
pub const MAX_REQUEST: usize = 256 * 1024;
/// The fds a request carries, in order: stdin, stdout, stderr,
/// `cgroup.procs`, the seccomp program, init's status pipe.
pub const REQUEST_FDS: usize = 6;
/// Where sandbox cgroups are (`cgroup::SANDBOXES`).
const SANDBOX_CGROUPS: &str = "/sys/fs/cgroup/sandboxes/";
/// `CGROUP2_SUPER_MAGIC`.
const CGROUP2_MAGIC: i64 = 0x6367_7270;
/// Signals passed on to the service.
const FORWARDED: [libc::c_int; 6] = [
    libc::SIGTERM,
    libc::SIGINT,
    libc::SIGHUP,
    libc::SIGQUIT,
    libc::SIGUSR1,
    libc::SIGUSR2,
];

/// Why a request was refused or failed; its text is the reply.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct Refused(String);

impl Refused {
    fn new(reason: impl Into<String>) -> Self {
        Self(reason.into())
    }
}

impl From<std::io::Error> for Refused {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<rustix::io::Errno> for Refused {
    fn from(error: rustix::io::Errno) -> Self {
        Self(error.to_string())
    }
}

/// A request's bytes: the uid (4 bytes, little endian), then each argument
/// NUL-terminated.
pub fn encode(uid: u32, argv: &[OsString]) -> Vec<u8> {
    let mut bytes = uid.to_le_bytes().to_vec();
    for arg in argv {
        bytes.extend_from_slice(arg.as_bytes());
        bytes.push(0);
    }
    bytes
}

/// A request's uid and arguments. Refuses a uid outside the slots, an
/// argument with a NUL, and anything malformed.
pub fn decode(bytes: &[u8]) -> Result<(u32, Vec<CString>), Refused> {
    if bytes.len() > MAX_REQUEST {
        return Err(Refused::new("the request is too large"));
    }
    let (uid, rest) = bytes
        .split_first_chunk::<4>()
        .ok_or_else(|| Refused::new("the request has no uid"))?;
    let uid = u32::from_le_bytes(*uid);
    if !(SLOT_BASE..SLOT_BASE + SLOTS).contains(&uid) {
        return Err(Refused(format!("uid {uid} is not a sandbox slot's")));
    }
    let Some(body) = rest.strip_suffix(&[0]) else {
        return Err(Refused::new("the arguments don't end in NUL"));
    };
    let argv = body
        .split(|byte| *byte == 0)
        .map(|arg| CString::new(arg).map_err(|_| Refused::new("an argument holds a NUL")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((uid, argv))
}

/// Whether `link` (where an fd's `/proc/self/fd` link points) is a sandbox
/// cgroup's `cgroup.procs`: `/sys/fs/cgroup/sandboxes/sb-<id>/cgroup.procs`.
pub fn is_sandbox_procs(link: &[u8]) -> bool {
    let Some(rest) = link.strip_prefix(SANDBOX_CGROUPS.as_bytes()) else {
        return false;
    };
    let Some(name) = rest.strip_suffix(b"/cgroup.procs") else {
        return false;
    };
    name.starts_with(b"sb-")
        && name.len() > 3
        && name[3..]
            .iter()
            .all(|byte| byte.is_ascii_hexdigit() || *byte == b'-')
}

/// `procs` must be a sandbox cgroup's `cgroup.procs`, on cgroup2: the only
/// file the spawner's child writes before it drops its capabilities.
fn check_procs(procs: &OwnedFd) -> Result<(), Refused> {
    let statfs = rustix::fs::fstatfs(procs)?;
    if statfs.f_type != CGROUP2_MAGIC {
        return Err(Refused::new("the cgroup fd is not on cgroup2"));
    }
    let link = std::fs::read_link(format!("/proc/self/fd/{}", procs.as_raw_fd()))?;
    if !is_sandbox_procs(link.as_os_str().as_bytes()) {
        return Err(Refused::new(
            "the cgroup fd is not a sandbox's cgroup.procs",
        ));
    }
    Ok(())
}

/// Run the spawner: `args` are the service binary and its arguments. Never
/// returns while the service runs; exits with its status.
pub fn main() -> std::process::ExitCode {
    match run() {
        Ok(code) => std::process::ExitCode::from(code),
        Err(error) => {
            eprintln!("code_sandbox_spawner: {error}");
            std::process::ExitCode::from(1)
        }
    }
}

fn run() -> Result<u8, rootcause::Report> {
    let args: Vec<CString> = std::env::args_os()
        .skip(1)
        .map(|arg| CString::new(arg.as_bytes()))
        .collect::<Result<_, _>>()?;
    if args.is_empty() {
        return Err(rootcause::report!(
            "usage: code_sandbox_spawner <service> [args...]"
        ));
    }
    // SAFETY: prctl with integer arguments.
    check(unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) })?;
    if !crate::spawn::can_switch_uid() {
        return Err(rootcause::report!(
            "the spawner needs CAP_SETUID and CAP_SETGID; start it through the entrypoint"
        ));
    }
    crate::confine::UidGuard::new()?.install()?;
    let (ours, theirs) = rustix::net::socketpair(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::SEQPACKET,
        rustix::net::SocketFlags::CLOEXEC,
        None,
    )?;
    let signals = block_signals()?;
    let service = start_service(&args, &theirs)?;
    drop(theirs);
    let mut socket = Some(ours);
    loop {
        let mut polled = vec![libc::pollfd {
            fd: signals.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        }];
        if let Some(socket) = &socket {
            polled.push(libc::pollfd {
                fd: socket.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            });
        }
        // SAFETY: `polled` is a valid array of its length.
        let ready = unsafe { libc::poll(polled.as_mut_ptr(), polled.len() as libc::nfds_t, -1) };
        if ready < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error.into());
        }
        if polled[0].revents != 0 {
            for signal in read_signals(&signals)? {
                if signal == libc::SIGCHLD {
                    if let Some(status) = reap(service) {
                        return Ok(status);
                    }
                } else if FORWARDED.contains(&signal) {
                    // SAFETY: kill with integer arguments.
                    unsafe { libc::kill(service, signal) };
                }
            }
        }
        if polled.get(1).is_some_and(|socket| socket.revents != 0)
            && let Some(open) = &socket
            && !serve(open)?
        {
            // The service closed its end: nothing more to spawn.
            socket = None;
        }
    }
}

fn check(result: libc::c_int) -> std::io::Result<()> {
    if result != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Block the signals the loop reads, and a signalfd for them.
fn block_signals() -> std::io::Result<OwnedFd> {
    // SAFETY: sigset operations on a local set, then sigprocmask and
    // signalfd with it; the fd returned is owned here.
    unsafe {
        let mut set = MaybeUninit::<libc::sigset_t>::zeroed().assume_init();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGCHLD);
        for signal in FORWARDED {
            libc::sigaddset(&mut set, signal);
        }
        check(libc::sigprocmask(
            libc::SIG_BLOCK,
            &set,
            std::ptr::null_mut(),
        ))?;
        let fd = libc::signalfd(-1, &set, libc::SFD_CLOEXEC);
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(std::os::fd::FromRawFd::from_raw_fd(fd))
    }
}

/// Every signal waiting on `signals`.
fn read_signals(signals: &OwnedFd) -> std::io::Result<Vec<libc::c_int>> {
    let mut info = [0u8; std::mem::size_of::<libc::signalfd_siginfo>()];
    let read = rustix::io::read(signals, &mut info)?;
    if read != info.len() {
        return Ok(Vec::new());
    }
    let signal = u32::from_ne_bytes([info[0], info[1], info[2], info[3]]);
    Ok(vec![libc::c_int::try_from(signal).unwrap_or(0)])
}

/// Reap every exited child; the service's exit status once it is among
/// them.
fn reap(service: libc::pid_t) -> Option<u8> {
    let mut exited = None;
    loop {
        let mut status = 0;
        // SAFETY: waitpid on any child, without blocking.
        let pid = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
        if pid <= 0 {
            return exited;
        }
        if pid == service {
            exited = Some(if libc::WIFEXITED(status) {
                u8::try_from(libc::WEXITSTATUS(status)).unwrap_or(1)
            } else {
                128u8.saturating_add(u8::try_from(libc::WTERMSIG(status)).unwrap_or(0))
            });
        }
    }
}

/// Clear every signal mask bit, for a child about to exec.
fn unblock_signals() {
    // SAFETY: sigprocmask with a local empty set.
    unsafe {
        let mut set = MaybeUninit::<libc::sigset_t>::zeroed().assume_init();
        libc::sigemptyset(&mut set);
        libc::sigprocmask(libc::SIG_SETMASK, &set, std::ptr::null_mut());
    }
}

/// `capset(2)` to nothing, and clear the ambient set.
fn drop_capabilities() -> std::io::Result<()> {
    #[repr(C)]
    struct Header {
        version: u32,
        pid: libc::c_int,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Data {
        effective: u32,
        permitted: u32,
        inheritable: u32,
    }
    // SAFETY: prctl and capset with valid, local arguments.
    unsafe {
        check(libc::prctl(
            libc::PR_CAP_AMBIENT,
            libc::PR_CAP_AMBIENT_CLEAR_ALL,
            0,
            0,
            0,
        ))?;
        let header = Header {
            version: 0x2008_0522,
            pid: 0,
        };
        let none = [Data {
            effective: 0,
            permitted: 0,
            inheritable: 0,
        }; 2];
        if libc::syscall(libc::SYS_capset, &header as *const Header, none.as_ptr()) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        check(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0))
    }
}

/// Fork and exec the service with no capabilities, its socket at
/// [`SPAWNER_FD`].
fn start_service(args: &[CString], socket: &OwnedFd) -> std::io::Result<libc::pid_t> {
    let mut argv: Vec<*const libc::c_char> = args.iter().map(|arg| arg.as_ptr()).collect();
    argv.push(std::ptr::null());
    // SAFETY: this process is single-threaded, so the child may run
    // anything; it execs or exits.
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(std::io::Error::last_os_error());
    }
    if pid == 0 {
        unblock_signals();
        // SAFETY: dup2 onto a fixed fd (clearing close-on-exec there), then
        // execv with NUL-terminated arrays that outlive the call.
        unsafe {
            if libc::dup2(socket.as_raw_fd(), SPAWNER_FD) < 0 || drop_capabilities().is_err() {
                libc::_exit(126);
            }
            libc::execv(argv[0], argv.as_ptr());
            libc::_exit(127);
        }
    }
    Ok(pid)
}

/// Answer one request on `socket`. `false` once the service closed it.
fn serve(socket: &OwnedFd) -> std::io::Result<bool> {
    let mut bytes = vec![0u8; MAX_REQUEST + 1];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(REQUEST_FDS))];
    let mut control = rustix::net::RecvAncillaryBuffer::new(&mut space);
    let received = rustix::net::recvmsg(
        socket,
        &mut [std::io::IoSliceMut::new(&mut bytes)],
        &mut control,
        rustix::net::RecvFlags::CMSG_CLOEXEC,
    )?;
    let mut fds = Vec::new();
    for message in control.drain() {
        if let rustix::net::RecvAncillaryMessage::ScmRights(received) = message {
            fds.extend(received);
        }
    }
    if received.bytes == 0 && fds.is_empty() {
        return Ok(false);
    }
    let truncated = received
        .flags
        .intersects(rustix::net::ReturnFlags::TRUNC | rustix::net::ReturnFlags::CTRUNC);
    let answer = if truncated {
        Err(Refused::new("the request was truncated"))
    } else {
        spawn(&bytes[..received.bytes], fds)
    };
    match answer {
        Ok(pidfd) => reply(socket, b"ok", Some(pidfd.as_fd())),
        Err(error) => reply(socket, format!("error: {error}").as_bytes(), None),
    }?;
    Ok(true)
}

fn reply(socket: &OwnedFd, message: &[u8], fd: Option<BorrowedFd<'_>>) -> std::io::Result<()> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = rustix::net::SendAncillaryBuffer::new(&mut space);
    let fds: Vec<BorrowedFd<'_>> = fd.into_iter().collect();
    if !fds.is_empty() {
        control.push(rustix::net::SendAncillaryMessage::ScmRights(&fds));
    }
    rustix::net::sendmsg(
        socket,
        &[std::io::IoSlice::new(message)],
        &mut control,
        rustix::net::SendFlags::empty(),
    )?;
    Ok(())
}

/// Start one bwrap for a request; a pidfd for it.
fn spawn(request: &[u8], fds: Vec<OwnedFd>) -> Result<OwnedFd, Refused> {
    let (uid, args) = decode(request)?;
    let [stdin, stdout, stderr, procs, program, status]: [OwnedFd; REQUEST_FDS] = fds
        .try_into()
        .map_err(|_| Refused(format!("a request carries {REQUEST_FDS} fds")))?;
    check_procs(&procs)?;
    let bwrap = CString::new(BWRAP).map_err(|_| Refused::new("bad bwrap path"))?;
    let mut argv: Vec<*const libc::c_char> = vec![bwrap.as_ptr()];
    argv.extend(args.iter().map(|arg| arg.as_ptr()));
    argv.push(std::ptr::null());
    let env: [*const libc::c_char; 1] = [std::ptr::null()];
    let (failed_read, failed_write) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC)?;
    let order = [&stdin, &stdout, &stderr, &procs, &program, &status].map(AsRawFd::as_raw_fd);
    // SAFETY: this process is single-threaded, so the child may run
    // anything; it execs bwrap or exits.
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    if pid == 0 {
        unblock_signals();
        let error = become_sandbox(order, uid).err().unwrap_or_else(|| {
            // SAFETY: execve with NUL-terminated arrays that outlive the
            // call; it returns only on failure.
            unsafe { libc::execve(bwrap.as_ptr(), argv.as_ptr(), env.as_ptr()) };
            std::io::Error::last_os_error()
        });
        let errno = error.raw_os_error().unwrap_or(libc::EIO).to_ne_bytes();
        // SAFETY: write to a pipe fd this child holds, then exit.
        unsafe {
            libc::write(failed_write.as_raw_fd(), errno.as_ptr().cast(), errno.len());
            libc::_exit(127);
        }
    }
    drop(failed_write);
    drop((stdin, stdout, stderr, procs, program, status));
    let mut errno = [0u8; 4];
    let read = rustix::io::read(&failed_read, &mut errno)?;
    if read == errno.len() {
        // SAFETY: reaping the child forked above, which has exited.
        unsafe { libc::waitpid(pid, std::ptr::null_mut(), 0) };
        let error = std::io::Error::from_raw_os_error(i32::from_ne_bytes(errno));
        return Err(Refused(format!("bwrap could not start: {error}")));
    }
    // Not reaped yet (only the loop reaps, after this returns), so the pid
    // is still this child's.
    let pid = rustix::process::Pid::from_raw(pid).ok_or_else(|| Refused::new("bad pid"))?;
    Ok(rustix::process::pidfd_open(
        pid,
        rustix::process::PidfdFlags::empty(),
    )?)
}

/// In the forked child: put the request's fds in place, join the sandbox's
/// cgroup, take the slot's uid and gid and drop every capability.
fn become_sandbox(fds: [RawFd; REQUEST_FDS], uid: u32) -> std::io::Result<()> {
    // Above every target first, so no dup2 overwrites a source.
    let mut lifted = [0; REQUEST_FDS];
    for (index, fd) in fds.into_iter().enumerate() {
        // SAFETY: fcntl(F_DUPFD_CLOEXEC) on an fd this child holds.
        let copy = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 10) };
        if copy < 0 {
            return Err(std::io::Error::last_os_error());
        }
        lifted[index] = copy;
    }
    let [stdin, stdout, stderr, procs, program, status] = lifted;
    // SAFETY: a borrow of an fd this child holds, for the write.
    crate::cgroup::join(&unsafe { BorrowedFd::borrow_raw(procs) })?;
    for (source, target) in [
        (stdin, 0),
        (stdout, 1),
        (stderr, 2),
        (status, STATUS_FD),
        (program, SECCOMP_FD),
    ] {
        // SAFETY: dup2 between fds this child holds.
        if unsafe { libc::dup2(source, target) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    // SAFETY: id changes with integer arguments, allowed by the UidGuard
    // only for a slot's ids.
    unsafe {
        check(libc::setgroups(0, std::ptr::null()))?;
        check(libc::setresgid(uid, uid, uid))?;
        check(libc::setresuid(uid, uid, uid))?;
    }
    drop_capabilities()
}

#[cfg(test)]
mod test;
