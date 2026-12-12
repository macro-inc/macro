use super::*;
use crate::cgroup::LimitEvents;

const MIB: u64 = 1 << 20;

#[test]
fn limits_follow_the_profile_table() {
    let (attended, scratch) = limits(Profile::Attended, Priority::Attended);
    assert_eq!(
        (
            attended.memory_max,
            attended.pids_max,
            attended.cpu_weight,
            scratch
        ),
        (512 * MIB, 128, 100, 64 * MIB)
    );
    let (background, _) = limits(Profile::Unattended, Priority::Background);
    assert_eq!(background.cpu_weight, 20);
    let (module, scratch) = limits(Profile::AttendedWithModule, Priority::Attended);
    assert_eq!((module.memory_max, scratch), (768 * MIB, 256 * MIB));
    let (check, _) = limits(Profile::Check, Priority::Attended);
    assert_eq!(check.memory_max, 1024 * MIB);
    assert_eq!(check.cpu_quota, crate::cgroup::CPU_PERIOD * 2, "two CPUs");
    assert_eq!(attended.cpu_quota, crate::cgroup::CPU_PERIOD, "one CPU");
}

#[test]
fn the_warm_up_cache_goes_to_one_check_and_the_template_to_every_check() {
    let mut state = CheckCacheState::Warming("/w".into());
    assert_eq!(state.for_check(), Some(CheckCache::Warm("/w".into())));
    assert_eq!(state.for_check(), None, "never a second writer");
    let mut state = CheckCacheState::Seeded("/t".into());
    assert_eq!(state.for_check(), Some(CheckCache::Seed("/t".into())));
    assert_eq!(state.for_check(), Some(CheckCache::Seed("/t".into())));
    assert_eq!(CheckCacheState::Cold.for_check(), None);
}

#[test]
fn the_template_is_copied_without_links_within_its_budget() {
    let from = tempfile::tempdir().expect("tempdir");
    let parent = tempfile::tempdir().expect("tempdir");
    std::fs::write(from.path().join("check_cache_v2"), b"abcd").expect("write");
    std::fs::create_dir(from.path().join("npm")).expect("mkdir");
    std::os::unix::fs::symlink("/etc/passwd", from.path().join("link")).expect("symlink");
    let to = parent.path().join("template");
    let mut budget = 10;
    copy_template(from.path(), &to, 0, &mut budget).expect("copied");
    assert_eq!(budget, 6);
    assert_eq!(
        std::fs::read(to.join("check_cache_v2")).expect("read"),
        b"abcd"
    );
    assert!(to.join("npm").is_dir());
    assert!(!to.join("link").exists());
    let mut small = 2;
    assert!(copy_template(from.path(), &parent.path().join("small"), 0, &mut small).is_err());
}

#[test]
fn limits_are_attributed_from_the_cgroup_not_the_exit_code() {
    let none = LimitEvents::default();
    let oom = LimitEvents {
        oom_kill: true,
        ..none
    };
    let pids = LimitEvents {
        pids_max: true,
        ..none
    };
    assert_eq!(
        attribute(oom, false, None, None, 0, 64 * MIB),
        Some(LimitHit::Memory)
    );
    assert_eq!(
        attribute(none, false, Some(libc::SIGTRAP), None, 0, 64 * MIB),
        Some(LimitHit::Memory)
    );
    assert_eq!(
        attribute(none, true, Some(libc::SIGKILL), None, 0, 64 * MIB),
        Some(LimitHit::Cpu)
    );
    assert_eq!(
        attribute(pids, false, None, Some(1), 0, 64 * MIB),
        Some(LimitHit::Pids)
    );
    assert_eq!(
        attribute(none, false, None, Some(1), 64 * MIB - 1024, 64 * MIB),
        Some(LimitHit::Scratch)
    );
    // A program that exits 137 by itself hit nothing.
    assert_eq!(attribute(none, false, None, Some(137), 0, 64 * MIB), None);
    // A full scratch that still succeeded is no failure.
    assert_eq!(
        attribute(none, false, None, Some(0), 64 * MIB, 64 * MIB),
        None
    );
}

#[test]
fn run_layouts_point_deno_at_the_relays() {
    let layout = Sandbox::layout(Profile::AttendedWithModule);
    assert_eq!(layout.sdk_address.as_deref(), Some("127.0.0.1:18080"));
    assert_eq!(layout.module_address.as_deref(), Some("127.0.0.1:18081"));
    assert_eq!(layout.run_dir, PathBuf::from("/sandbox/run"));
    let check = Sandbox::layout(Profile::Check);
    assert_eq!(check.sdk_address, None);
    assert_eq!(check.types_dir, Some(PathBuf::from("/sandbox/types")));
    let argv: Vec<String> = run_argv(Profile::Attended, 128)
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert!(
        argv.contains(&"--allow-net=127.0.0.1:18080".to_owned()),
        "{argv:?}"
    );
    assert!(
        argv.contains(&"--v8-flags=--max-old-space-size=128,--jitless".to_owned()),
        "{argv:?}"
    );
}
