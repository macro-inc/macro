//! The sandbox's seccomp filter: Docker's default profile, vendored and
//! pinned (`seccomp/README.md`), evaluated for a process holding no
//! capabilities on this machine's architecture, plus a short tighten-only
//! list. Compiled once at startup with libseccomp; bwrap loads it from a
//! memfd (`--seccomp`) just before it runs the sandbox's init.

use std::io::{Seek, Write};
use std::os::fd::OwnedFd;

use libseccomp::{
    ScmpAction, ScmpArch, ScmpArgCompare, ScmpCompareOp, ScmpFilterContext, ScmpSyscall,
};
use serde::Deserialize;

/// `moby/profiles` `seccomp/default.json` at the commit `seccomp/README.md` names.
pub const DOCKER_DEFAULT: &str = include_str!("../seccomp/docker-default.json");
/// SHA-256 of [`DOCKER_DEFAULT`], as `seccomp/README.md` records it.
pub const DOCKER_DEFAULT_SHA256: &str =
    "3320527d4568265ac97a077609b1bfd4cfd0d789eeb9239b7e094b1526675406";

/// Syscalls refused on top of the profile, whatever it allows. Most are
/// already refused to a process without capabilities; listing them keeps
/// them refused if a profile update loosens one. `clone3` answers ENOSYS so
/// libc falls back to `clone`, whose namespace flags the profile refuses.
pub const TIGHTEN: &[(&str, Refusal)] = &[
    ("ptrace", Refusal::Eperm),
    ("process_vm_readv", Refusal::Eperm),
    ("process_vm_writev", Refusal::Eperm),
    ("process_madvise", Refusal::Eperm),
    ("pidfd_getfd", Refusal::Eperm),
    ("userfaultfd", Refusal::Eperm),
    ("io_uring_setup", Refusal::Eperm),
    ("io_uring_enter", Refusal::Eperm),
    ("io_uring_register", Refusal::Eperm),
    ("perf_event_open", Refusal::Eperm),
    ("bpf", Refusal::Eperm),
    ("keyctl", Refusal::Eperm),
    ("add_key", Refusal::Eperm),
    ("request_key", Refusal::Eperm),
    ("personality", Refusal::Eperm),
    ("kcmp", Refusal::Eperm),
    ("unshare", Refusal::Eperm),
    ("setns", Refusal::Eperm),
    ("mount", Refusal::Eperm),
    ("umount", Refusal::Eperm),
    ("umount2", Refusal::Eperm),
    ("mount_setattr", Refusal::Eperm),
    ("fsopen", Refusal::Eperm),
    ("fsconfig", Refusal::Eperm),
    ("fsmount", Refusal::Eperm),
    ("fspick", Refusal::Eperm),
    ("open_tree", Refusal::Eperm),
    ("move_mount", Refusal::Eperm),
    ("clone3", Refusal::Enosys),
];

/// How a tightened syscall is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// `EPERM`, as the profile refuses what it doesn't list.
    Eperm,
    /// `ENOSYS`, so callers fall back to an older syscall.
    Enosys,
}

impl Refusal {
    fn errno(self) -> i32 {
        match self {
            Self::Eperm => libc::EPERM,
            Self::Enosys => libc::ENOSYS,
        }
    }
}

/// A compiled filter: classic BPF for this machine's architecture.
#[derive(Clone)]
pub struct SeccompFilter {
    bpf: Vec<u8>,
    /// Profile syscalls this machine's libseccomp doesn't know (newer
    /// kernels' or other architectures'): refused by the default action.
    pub unknown: Vec<String>,
}

impl SeccompFilter {
    /// The BPF program, `struct sock_filter` records in native byte order.
    pub fn bpf(&self) -> &[u8] {
        &self.bpf
    }

    /// A fresh memfd holding the program, read from its start: bwrap reads
    /// its `--seccomp` fd to the end, so each sandbox needs its own.
    pub fn memfd(&self) -> std::io::Result<OwnedFd> {
        let fd = rustix::fs::memfd_create("code-sandbox-seccomp", rustix::fs::MemfdFlags::CLOEXEC)?;
        let mut file = std::fs::File::from(fd);
        file.write_all(&self.bpf)?;
        file.rewind()?;
        Ok(file.into())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    default_action: String,
    default_errno_ret: Option<i32>,
    #[expect(
        dead_code,
        reason = "parsed so a changed shape fails; the filter covers only the native architecture"
    )]
    arch_map: Vec<serde_json::Value>,
    syscalls: Vec<Rule>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Rule {
    names: Vec<String>,
    action: String,
    errno_ret: Option<i32>,
    #[serde(default)]
    args: Vec<Arg>,
    #[serde(default)]
    includes: Condition,
    #[serde(default)]
    excludes: Condition,
    #[expect(dead_code, reason = "documentation in the profile")]
    comment: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Condition {
    #[serde(default)]
    caps: Vec<String>,
    #[serde(default)]
    arches: Vec<String>,
    min_kernel: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Arg {
    index: u32,
    value: u64,
    #[serde(default)]
    value_two: u64,
    op: String,
}

/// What the profile is evaluated for.
pub(crate) struct Target {
    /// Docker's name for the architecture (`amd64`, `arm64`).
    pub(crate) arch: &'static str,
    /// The running kernel's `(major, minor)`.
    pub(crate) kernel: (u32, u32),
}

impl Target {
    pub(crate) fn native() -> Result<Self, rootcause::Report> {
        let arch = match std::env::consts::ARCH {
            "x86_64" => "amd64",
            "aarch64" => "arm64",
            other => return Err(rootcause::report!("the sandbox doesn't support {other}")),
        };
        let release = rustix::system::uname();
        let release = release.release().to_string_lossy().into_owned();
        Ok(Self {
            arch,
            kernel: kernel_version(&release)
                .ok_or_else(|| rootcause::report!("unreadable kernel release {release}"))?,
        })
    }
}

/// `(major, minor)` of a kernel release such as `6.12.40-63.114.amzn2023.x86_64`.
pub(crate) fn kernel_version(release: &str) -> Option<(u32, u32)> {
    use nom::{
        Parser,
        character::complete::{char, u32 as number},
    };
    let (_, (major, _, minor)) = (number::<_, nom::error::Error<&str>>, char('.'), number)
        .parse(release)
        .ok()?;
    Some((major, minor))
}

impl Condition {
    /// Whether this `includes` holds for a process with no capabilities.
    fn included(&self, target: &Target) -> bool {
        // Docker includes a rule only if every listed capability is held.
        self.caps.is_empty()
            && (self.arches.is_empty() || self.arches.iter().any(|arch| arch == target.arch))
            && self
                .min_kernel
                .as_deref()
                .is_none_or(|min| kernel_version(min).is_some_and(|min| target.kernel >= min))
    }

    /// Whether this `excludes` drops the rule for a process with no capabilities.
    fn excluded(&self, target: &Target) -> bool {
        // Docker excludes a rule if any listed capability is held: none is.
        self.arches.iter().any(|arch| arch == target.arch)
            || self
                .min_kernel
                .as_deref()
                .is_some_and(|min| kernel_version(min).is_some_and(|min| target.kernel >= min))
    }
}

/// Compile [`DOCKER_DEFAULT`] plus [`TIGHTEN`] for this machine.
pub fn compile() -> Result<SeccompFilter, rootcause::Report> {
    compile_profile(DOCKER_DEFAULT, &Target::native()?)
}

pub(crate) fn compile_profile(
    profile: &str,
    target: &Target,
) -> Result<SeccompFilter, rootcause::Report> {
    let profile: Profile = serde_json::from_str(profile)?;
    let default_errno = profile.default_errno_ret.unwrap_or(libc::EPERM);
    if profile.default_action != "SCMP_ACT_ERRNO" {
        return Err(rootcause::report!(
            "the seccomp profile's default action is {}, not SCMP_ACT_ERRNO",
            profile.default_action
        ));
    }
    let mut filter = ScmpFilterContext::new(ScmpAction::Errno(default_errno))?;
    // A syscall made through another architecture's ABI (int 0x80, x32)
    // kills the process: the filter covers only the native one.
    filter.set_act_badarch(ScmpAction::KillProcess)?;
    debug_assert!(filter.is_arch_present(ScmpArch::native())?);
    let mut unknown = Vec::new();
    for rule in &profile.syscalls {
        if !rule.includes.included(target) || rule.excludes.excluded(target) {
            continue;
        }
        let action = match rule.action.as_str() {
            "SCMP_ACT_ALLOW" => ScmpAction::Allow,
            "SCMP_ACT_ERRNO" => ScmpAction::Errno(rule.errno_ret.unwrap_or(default_errno)),
            other => return Err(rootcause::report!("unsupported seccomp action {other}")),
        };
        let conditions = rule
            .args
            .iter()
            .map(|arg| {
                let op = match arg.op.as_str() {
                    "SCMP_CMP_NE" => ScmpCompareOp::NotEqual,
                    "SCMP_CMP_LT" => ScmpCompareOp::Less,
                    "SCMP_CMP_LE" => ScmpCompareOp::LessOrEqual,
                    "SCMP_CMP_EQ" => ScmpCompareOp::Equal,
                    "SCMP_CMP_GE" => ScmpCompareOp::GreaterEqual,
                    "SCMP_CMP_GT" => ScmpCompareOp::Greater,
                    // Docker's MASKED_EQ: (arg & value) == valueTwo.
                    "SCMP_CMP_MASKED_EQ" => {
                        return Ok(ScmpArgCompare::new(
                            arg.index,
                            ScmpCompareOp::MaskedEqual(arg.value),
                            arg.value_two,
                        ));
                    }
                    other => {
                        return Err(rootcause::report!("unsupported seccomp comparison {other}"));
                    }
                };
                Ok(ScmpArgCompare::new(arg.index, op, arg.value))
            })
            .collect::<Result<Vec<_>, rootcause::Report>>()?;
        for name in &rule.names {
            if TIGHTEN.iter().any(|(tight, _)| tight == name) {
                continue;
            }
            let Ok(syscall) = ScmpSyscall::from_name(name) else {
                unknown.push(name.clone());
                continue;
            };
            if conditions.is_empty() {
                filter.add_rule(action, syscall)?;
            } else {
                filter.add_rule_conditional(action, syscall, &conditions)?;
            }
        }
    }
    for (name, refusal) in TIGHTEN {
        // The profile's rules for these were skipped above, so the default
        // action already refuses them with EPERM (libseccomp refuses a rule
        // that repeats the default). A name this libseccomp doesn't know is
        // refused by default too.
        if refusal.errno() == default_errno {
            continue;
        }
        if let Ok(syscall) = ScmpSyscall::from_name(name) {
            filter.add_rule(ScmpAction::Errno(refusal.errno()), syscall)?;
        }
    }
    unknown.sort();
    unknown.dedup();
    Ok(SeccompFilter {
        bpf: filter.export_bpf_mem()?,
        unknown,
    })
}

#[cfg(test)]
mod test;
