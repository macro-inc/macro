use super::*;

fn line(plan: &Plan) -> String {
    plan.argv()
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

fn base() -> Plan {
    Plan {
        bwrap: "/usr/bin/bwrap".into(),
        deno: "/usr/local/bin/deno".into(),
        init: "/app/code_sandbox_init".into(),
        libraries: vec![
            "/lib/x86_64-linux-gnu/libc.so.6".into(),
            "/lib64/ld-linux-x86-64.so.2".into(),
        ],
        egress: None,
        relays: Vec::new(),
        runtime: Vec::new(),
        types: None,
        check_cache: None,
        scratch_bytes: 64 << 20,
        env: Vec::new(),
        deno_argv: vec![
            SANDBOX_DENO.into(),
            "run".into(),
            "/sandbox/run/bootstrap.mjs".into(),
        ],
        preboot: false,
    }
}

const NAMESPACES: &str = "--unshare-user --unshare-pid --unshare-net --unshare-ipc --unshare-uts --unshare-cgroup \
     --disable-userns --uid 1000 --gid 1000 --hostname sandbox --cap-drop ALL --die-with-parent \
     --new-session --clearenv --seccomp 4 \
     --ro-bind /lib/x86_64-linux-gnu/libc.so.6 /lib/x86_64-linux-gnu/libc.so.6 \
     --ro-bind /lib64/ld-linux-x86-64.so.2 /lib64/ld-linux-x86-64.so.2 \
     --ro-bind /usr/local/bin/deno /sandbox/bin/deno --ro-bind /app/code_sandbox_init /sandbox/bin/init";
const ENV: &str = "--setenv DENO_DIR /sandbox/run/cache --setenv HOME /sandbox/run/home \
     --setenv TMPDIR /sandbox/run/tmp --setenv DENO_NO_UPDATE_CHECK 1 --setenv NO_COLOR 1";

#[test]
fn a_run_with_a_module_has_three_relays_and_a_proxy() {
    let plan = Plan {
        egress: Some("/run/code-execution/sandboxes/abc".into()),
        relays: vec![
            Relay {
                port: 18080,
                socket: "sdk.sock",
            },
            Relay {
                port: 18081,
                socket: "module.sock",
            },
            Relay {
                port: 18082,
                socket: "npm.sock",
            },
        ],
        runtime: vec![(
            "bootstrap.mjs".into(),
            "/run/code-execution/runtime/bootstrap.mjs".into(),
        )],
        scratch_bytes: 256 << 20,
        env: vec![
            ("HTTPS_PROXY".into(), "http://127.0.0.1:18082".into()),
            ("NO_PROXY".into(), "127.0.0.1".into()),
        ],
        preboot: true,
        ..base()
    };
    assert_eq!(
        line(&plan),
        format!(
            "{NAMESPACES} --ro-bind /run/code-execution/sandboxes/abc /sandbox/egress \
             --proc /proc --dev /dev --size 268435456 --perms 0755 --tmpfs /sandbox/run \
             --dir /sandbox/run/tmp --dir /sandbox/run/home --dir /sandbox/run/cache \
             --ro-bind /run/code-execution/runtime/bootstrap.mjs /sandbox/run/bootstrap.mjs \
             --remount-ro / --chdir /sandbox/run {ENV} \
             --setenv HTTPS_PROXY http://127.0.0.1:18082 --setenv NO_PROXY 127.0.0.1 \
             -- /sandbox/bin/init --status-fd 3 --preboot \
             --relay 18080=/sandbox/egress/sdk.sock --relay 18081=/sandbox/egress/module.sock \
             --relay 18082=/sandbox/egress/npm.sock \
             -- /sandbox/bin/deno run /sandbox/run/bootstrap.mjs"
        )
    );
}

#[test]
fn a_check_has_types_and_no_egress() {
    let plan = Plan {
        types: Some("/run/code-execution/types".into()),
        deno_argv: vec![SANDBOX_DENO.into(), "check".into()],
        ..base()
    };
    assert_eq!(
        line(&plan),
        format!(
            "{NAMESPACES} --ro-bind /run/code-execution/types /sandbox/types \
             --proc /proc --dev /dev --size 67108864 --perms 0755 --tmpfs /sandbox/run \
             --dir /sandbox/run/tmp --dir /sandbox/run/home --dir /sandbox/run/cache \
             --remount-ro / --chdir /sandbox/run {ENV} \
             -- /sandbox/bin/init --status-fd 3 -- /sandbox/bin/deno check"
        )
    );
}

#[test]
fn a_seeded_check_gets_the_template_read_only_and_init_copies_it() {
    let plan = Plan {
        types: Some("/run/code-execution/types".into()),
        check_cache: Some(CheckCache::Seed("/run/code-execution/check-cache".into())),
        deno_argv: vec![SANDBOX_DENO.into(), "check".into()],
        ..base()
    };
    assert_eq!(
        line(&plan),
        format!(
            "{NAMESPACES} --ro-bind /run/code-execution/types /sandbox/types \
             --ro-bind /run/code-execution/check-cache /sandbox/check-cache \
             --proc /proc --dev /dev --size 67108864 --perms 0755 --tmpfs /sandbox/run \
             --dir /sandbox/run/tmp --dir /sandbox/run/home --dir /sandbox/run/cache \
             --remount-ro / --chdir /sandbox/run {ENV} \
             -- /sandbox/bin/init --status-fd 3 --seed-cache -- /sandbox/bin/deno check"
        )
    );
}

#[test]
fn the_warm_up_check_writes_its_cache_to_the_host() {
    let plan = Plan {
        types: Some("/run/code-execution/types".into()),
        check_cache: Some(CheckCache::Warm(
            "/run/code-execution/check-cache-warmup".into(),
        )),
        deno_argv: vec![SANDBOX_DENO.into(), "check".into()],
        ..base()
    };
    assert_eq!(
        line(&plan),
        format!(
            "{NAMESPACES} --ro-bind /run/code-execution/types /sandbox/types \
             --proc /proc --dev /dev --size 67108864 --perms 0755 --tmpfs /sandbox/run \
             --dir /sandbox/run/tmp --dir /sandbox/run/home --dir /sandbox/run/cache \
             --bind /run/code-execution/check-cache-warmup /sandbox/run/cache \
             --remount-ro / --chdir /sandbox/run {ENV} \
             -- /sandbox/bin/init --status-fd 3 -- /sandbox/bin/deno check"
        )
    );
}
