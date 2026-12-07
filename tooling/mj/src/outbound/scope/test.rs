#[test]
fn a_limited_enclosing_cgroup_is_kept() {
    let root = tempfile::tempdir().unwrap();
    let user = root.path().join(format!(
        "{}1000.service",
        crate::outbound::scope::USER_INSTANCE_PREFIX
    ));
    let scope = user.join("app.slice").join("run-capped.scope");
    let inner = scope.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(user.join("memory.max"), "8589934592\n").unwrap();
    std::fs::write(inner.join("memory.max"), "max\n").unwrap();
    std::fs::write(inner.join("cpu.max"), "max 100000\n").unwrap();

    assert_eq!(
        crate::outbound::scope::enclosing_limit(inner.to_str().unwrap()),
        None
    );

    std::fs::write(scope.join("memory.max"), "4294967296\n").unwrap();
    assert_eq!(
        crate::outbound::scope::enclosing_limit(inner.to_str().unwrap()),
        Some(format!("{} memory.max=4294967296", scope.display()))
    );
}
