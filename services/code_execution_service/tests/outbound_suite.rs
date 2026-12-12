//! The Deno runtime's process-boundary suite (`code_execution_outbound::deno::suite`)
//! through the bubblewrap launcher: permissions, egress, limits, deadlines,
//! cancellation, redaction and every profile behave as they do in-process.
//! Run inside the service's container with `just code-sandbox-test`.

use std::collections::HashMap;
use std::path::PathBuf;

use code_execution_outbound::deno::launch::{Profile, runtime_files, write_check_types};
use code_execution_outbound::deno::suite;
use code_execution_sandbox::launcher::{BwrapLauncher, SandboxConfig};

#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn the_launcher_suite_passes_through_bwrap() {
    let config = SandboxConfig {
        bwrap: "/usr/bin/bwrap".into(),
        deno: "/usr/local/bin/deno".into(),
        init: PathBuf::from(env!("CARGO_BIN_EXE_code_sandbox_init")),
        state_dir: "/run/code-execution".into(),
        cgroups: code_execution_sandbox::cgroup::SANDBOXES.into(),
        heap_mb: suite::HEAP_MB,
        pool: HashMap::from([(Profile::Attended, 2), (Profile::Unattended, 1)]),
        uid_slots: true,
    };
    std::fs::create_dir_all(config.types_dir()).expect("types dir");
    write_check_types(&config.types_dir()).expect("declarations");
    // The service's own filter, as its `main` installs it: bwrap must work
    // under it.
    static GUARD: std::sync::Once = std::sync::Once::new();
    GUARD.call_once(|| {
        code_execution_sandbox::confine::UidGuard::new()
            .and_then(code_execution_sandbox::confine::UidGuard::install)
            .expect("the service's uid guard");
    });
    let seccomp = code_execution_sandbox::seccomp::compile().expect("seccomp");
    let launcher = BwrapLauncher::new(config, seccomp, runtime_files)
        .await
        .expect("a delegated cgroup and bwrap");
    suite::run(|| {
        let launcher = launcher.clone();
        async move { launcher }
    })
    .await;
    assert_eq!(launcher.live_sandboxes(), 0, "every sandbox was torn down");
    launcher.shutdown().await;
    assert_eq!(launcher.sandbox_cgroups(), 0);
}
