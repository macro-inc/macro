use super::*;

#[test]
fn key_value_files_parse() {
    let events = "low 0\nhigh 0\nmax 12\noom 1\noom_kill 1\noom_group_kill 0\n";
    assert_eq!(
        key_values(events),
        vec![
            ("low", 0),
            ("high", 0),
            ("max", 12),
            ("oom", 1),
            ("oom_kill", 1),
            ("oom_group_kill", 0)
        ]
    );
    assert_eq!(key_values("populated 0\nfrozen 0\n")[0], ("populated", 0));
    assert!(key_values("garbage\n").is_empty());
}

pub(crate) const NEEDS_CGROUP: &str = "needs a delegated cgroup (`just code-sandbox-test`)";

#[tokio::test]
#[ignore = "needs a delegated cgroup (`just code-sandbox-test`)"]
async fn a_sandbox_cgroup_is_limited_before_use_and_removed_after_kill() {
    let tree = CgroupTree::open(SANDBOXES).expect(NEEDS_CGROUP);
    let before = tree.live().expect("list");
    let limits = CgroupLimits {
        memory_max: 64 << 20,
        pids_max: 16,
        cpu_quota: Duration::from_millis(50),
        cpu_weight: 20,
    };
    let cgroup = tree.create(uuid::Uuid::now_v7(), &limits).expect("create");
    assert_eq!(cgroup.read("memory.max").expect("read").trim(), "67108864");
    assert_eq!(cgroup.read("pids.max").expect("read").trim(), "16");
    assert_eq!(cgroup.read("cpu.max").expect("read").trim(), "50000 100000");
    assert_eq!(cgroup.read("cpu.weight").expect("read").trim(), "20");
    assert_eq!(cgroup.read("memory.oom.group").expect("read").trim(), "1");
    assert_eq!(tree.live().expect("list"), before + 1);
    assert!(!cgroup.populated().expect("events"));
    assert_eq!(cgroup.events().expect("events"), LimitEvents::default());

    // A process that joins it is killed with it.
    let procs = cgroup.procs().expect("procs");
    let mut command = std::process::Command::new("/proc/self/exe");
    command.args(["--ignored", "--exact", "no::such::test"]);
    let mut command = tokio::process::Command::from(command);
    // SAFETY: `join` is a single write(2).
    unsafe {
        command.pre_exec(move || join(&procs));
    }
    let mut child = command
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("spawn");
    let _ = cgroup.kill();
    let _ = child.wait().await;
    cgroup.remove().await.expect("remove");
    assert_eq!(tree.live().expect("list"), before);
}
