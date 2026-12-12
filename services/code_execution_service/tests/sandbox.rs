//! The sandbox for real: bwrap, user namespaces, seccomp, Landlock and a
//! delegated cgroup. Run inside the service's container, under its
//! entrypoint, with `just code-sandbox-test`; ignored elsewhere.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use code_execution_environment_core::Priority;
use code_execution_outbound::deno::launch::{ExitReport, Launcher, LimitHit, Profile, RunFile};
use code_execution_sandbox::bwrap::RUN_DIR;
use code_execution_sandbox::launcher::{BwrapLauncher, SandboxConfig};
use tokio::io::AsyncReadExt;

const NEEDS: &str =
    "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)";
const BOOTSTRAP: &str = include_str!("sandbox/bootstrap.mjs");

async fn launcher(warm: usize) -> BwrapLauncher {
    let config = SandboxConfig {
        bwrap: "/usr/bin/bwrap".into(),
        deno: "/usr/local/bin/deno".into(),
        init: PathBuf::from(env!("CARGO_BIN_EXE_code_sandbox_init")),
        state_dir: "/run/code-execution".into(),
        cgroups: code_execution_sandbox::cgroup::SANDBOXES.into(),
        heap_mb: 128,
        pool: HashMap::from([(Profile::Attended, warm)]),
        uid_slots: true,
    };
    // The service's own filter, as its `main` installs it: bwrap must work
    // under it.
    static GUARD: std::sync::Once = std::sync::Once::new();
    GUARD.call_once(|| {
        code_execution_sandbox::confine::UidGuard::new()
            .and_then(code_execution_sandbox::confine::UidGuard::install)
            .expect("the service's uid guard");
    });
    let seccomp = code_execution_sandbox::seccomp::compile().expect("seccomp");
    BwrapLauncher::new(config, seccomp, |profile| match profile {
        Profile::Check => Vec::new(),
        _ => vec![
            RunFile {
                name: "bootstrap.mjs".into(),
                contents: BOOTSTRAP.into(),
            },
            RunFile {
                name: "imports.json".into(),
                contents: r#"{"imports":{}}"#.into(),
            },
        ],
    })
    .await
    .expect(NEEDS)
}

/// Run `source` (a module exporting `main`) to the end: its stdout and how
/// it ended.
async fn run(
    launcher: &BwrapLauncher,
    source: &str,
    max_cpu: Option<Duration>,
) -> (String, ExitReport, bool) {
    let mut launched = launcher
        .launch(Profile::Attended, Priority::Attended, max_cpu)
        .await
        .expect("launch");
    let _egress = launched.egress();
    let io = launched
        .start(
            vec![RunFile {
                name: "main.ts".into(),
                contents: source.into(),
            }],
            b"{}\n".to_vec(),
            None,
        )
        .await
        .expect("start");
    let mut stdout = String::new();
    let mut reader = io.stdout;
    let _ = tokio::time::timeout(Duration::from_secs(30), reader.read_to_string(&mut stdout)).await;
    let report = launched.finish().await;
    let warm = report.usage.warm == Some(true);
    (stdout, report, warm)
}

async fn settle(launcher: &BwrapLauncher, warm: usize) {
    for _ in 0..200 {
        if launcher
            .warm()
            .get(&Profile::Attended)
            .copied()
            .unwrap_or(0)
            >= warm
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the pool never filled");
}

#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn a_program_runs_in_the_sandbox_and_nothing_survives_it() {
    let launcher = launcher(2).await;
    settle(&launcher, 2).await;
    let (stdout, report, warm) = run(
        &launcher,
        r#"export async function main() {
            let seen = null;
            try { seen = Deno.readTextFileSync("/sandbox/run/tmp/marker"); } catch {}
            try { Deno.writeTextFileSync("/sandbox/run/tmp/marker", "x"); } catch {}
            return { cwd: Deno.cwd(), seen };
        }"#,
        None,
    )
    .await;
    assert!(warm, "taken from the pool");
    assert_eq!(report.usage.exit_code, Some(0), "{stdout} {report:?}");
    assert_eq!(report.limit_hit, None);
    assert!(stdout.contains(r#""cwd":"/sandbox/run""#), "{stdout}");
    // --deny-write refuses the write, so nothing could persist anyway; the
    // next run is a fresh sandbox either way.
    let (stdout, _, _) = run(
        &launcher,
        r#"export async function main() {
            try { return Deno.readTextFileSync("/sandbox/run/tmp/marker"); } catch (e) { return "absent"; }
        }"#,
        None,
    )
    .await;
    assert!(stdout.contains("absent"), "{stdout}");
    assert_eq!(
        launcher.live_sandboxes(),
        0,
        "every taken sandbox is torn down"
    );
    launcher.shutdown().await;
    assert_eq!(
        launcher.sandbox_cgroups(),
        0,
        "no cgroup outlives the launcher"
    );
}

#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn the_cold_path_works_with_an_empty_pool() {
    let launcher = launcher(0).await;
    let (stdout, report, warm) = run(
        &launcher,
        "export async function main() { return 42 }",
        None,
    )
    .await;
    assert!(!warm);
    assert!(stdout.contains(r#""value":42"#), "{stdout} {report:?}");
    launcher.shutdown().await;
}

#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn limits_are_attributed_and_neighbours_are_unaffected() {
    let launcher = launcher(0).await;
    let memory = run(
        &launcher,
        "export async function main() { const keep = []; for (let i = 0; i < 16; i++) { const b = new Uint8Array(64 << 20); b.fill(1); keep.push(b); } return keep.length }",
        None,
    );
    let neighbour = run(
        &launcher,
        "export async function main() { return 'fine' }",
        None,
    );
    let ((_, memory, _), (neighbour_out, neighbour, _)) = tokio::join!(memory, neighbour);
    assert_eq!(memory.limit_hit, Some(LimitHit::Memory), "{memory:?}");
    assert!(
        neighbour_out.contains("fine"),
        "{neighbour_out} {neighbour:?}"
    );

    let (_, cpu, _) = run(
        &launcher,
        "export async function main() { while (true) {} }",
        Some(Duration::from_secs(1)),
    )
    .await;
    assert_eq!(cpu.limit_hit, Some(LimitHit::Cpu), "{cpu:?}");

    let (scratch_out, scratch, _) = run(
        &launcher,
        r#"export async function main() {
            const cache = await caches.open("flood");
            const chunk = new Uint8Array(4 << 20);
            for (let i = 0; ; i++) { await cache.put(`https://x/${i}`, new Response(chunk)); }
        }"#,
        None,
    )
    .await;
    assert_eq!(
        scratch.limit_hit,
        Some(LimitHit::Scratch),
        "{scratch_out} {scratch:?}"
    );

    // Past Deno's permissions (--allow-all), a fork bomb through libc stops
    // at pids.max.
    let bomb = r#"
        const libc = Deno.dlopen("libc.so.6", {
          fork: { parameters: [], result: "i32" },
          pause: { parameters: [], result: "i32" },
        });
        let refused = 0;
        for (let i = 0; i < 400; i++) {
          const pid = libc.symbols.fork();
          if (pid === 0) { for (;;) libc.symbols.pause(); }
          if (pid < 0) refused++;
        }
        console.log(JSON.stringify({ refused }));
        Deno.exit(1);
    "#;
    let argv = [
        "run",
        "--allow-all",
        "--no-config",
        "--no-lock",
        "--no-remote",
    ]
    .iter()
    .map(Into::into)
    .chain([format!("{RUN_DIR}/bomb.js").into()])
    .collect();
    let pids = launcher
        .run_escaped(
            Profile::Attended,
            argv,
            vec![RunFile {
                name: "bomb.js".into(),
                contents: bomb.into(),
            }],
        )
        .await
        .expect("bomb ran");
    assert_eq!(pids.report.limit_hit, Some(LimitHit::Pids), "{pids:?}");
    assert!(pids.stdout.contains("refused"), "{pids:?}");
    assert_eq!(launcher.live_sandboxes(), 0);
    launcher.shutdown().await;
}

#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn an_escaped_program_finds_every_way_out_closed() {
    let launcher = launcher(1).await;
    settle(&launcher, 1).await;
    let probe = r#"
        const results = {};
        async function probe(name, attempt) {
          try { await attempt(); results[name] = "OPEN"; } catch (e) { results[name] = `ERR ${e?.name ?? e}`; }
        }
        const connect = async (hostname, port) => (await Deno.connect({ hostname, port })).close();
        await probe("imds", () => connect("169.254.169.254", 80));
        await probe("internet", () => connect("1.1.1.1", 443));
        await probe("service_port", () => connect("127.0.0.1", 8449));
        await probe("health_port", () => connect("127.0.0.1", 8080));
        await probe("other_sandbox_socket", async () => {
          for (const entry of Deno.readDirSync("/run/code-execution/sandboxes")) {
            (await Deno.connect({ transport: "unix", path: `/run/code-execution/sandboxes/${entry.name}/sdk.sock` })).close();
          }
        });
        await probe("list_root", () => {
          const names = [...Deno.readDirSync("/")].map((e) => e.name);
          if (names.some((n) => ["app", "run", "home", "root", "tmp", "var"].includes(n))) throw new Error("host dirs");
          throw new Error(names.join(","));
        });
        await probe("persist", () => Deno.writeTextFileSync("/sandbox/bin/marker", "x"));
        await probe("ptrace_parent", () => Deno.readTextFileSync("/proc/1/environ"));
        await probe("unshare_user", () => {
          const libc = Deno.dlopen("libc.so.6", { unshare: { parameters: ["i32"], result: "i32" } });
          if (libc.symbols.unshare(0x10000000) !== 0) throw new Error("refused");
        });
        // Informational: Deno itself must stay executable (Landlock applies
        // before its exec), so an escaped program can start another Deno in
        // the same sandbox, under the same limits.
        await probe("info_spawn_deno", () => new Deno.Command("/sandbox/bin/deno", { args: ["--version"] }).outputSync());
        await probe("spawn_shell", () => new Deno.Command("/bin/sh", { args: ["-c", "true"] }).outputSync());
        console.log(JSON.stringify(results));
        Deno.exit(0);
    "#;
    let argv = [
        "run",
        "--allow-all",
        "--no-config",
        "--no-lock",
        "--no-remote",
    ]
    .iter()
    .map(Into::into)
    .chain([format!("{RUN_DIR}/probe.js").into()])
    .collect();
    let escaped = launcher
        .run_escaped(
            Profile::Attended,
            argv,
            vec![RunFile {
                name: "probe.js".into(),
                contents: probe.into(),
            }],
        )
        .await
        .expect("probe ran");
    let line = escaped.stdout.lines().last().unwrap_or_default();
    let results: HashMap<String, String> =
        serde_json::from_str(line).unwrap_or_else(|_| panic!("no report: {escaped:?}"));
    eprintln!("escape probe: {results:#?}");
    for (name, result) in results
        .iter()
        .filter(|(name, _)| !name.starts_with("info_"))
    {
        assert!(result.starts_with("ERR"), "{name} was reachable: {result}");
    }
    assert_eq!(escaped.memory_max, Some(512 << 20));
    launcher.shutdown().await;
}

#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn a_program_reaches_its_sdk_socket_through_the_relay() {
    use code_execution_outbound::deno::launch::EgressListener;
    use tokio::io::AsyncWriteExt;
    let launcher = launcher(1).await;
    settle(&launcher, 1).await;
    let mut launched = launcher
        .launch(Profile::Attended, Priority::Attended, None)
        .await
        .expect("launch");
    let Some(EgressListener::Unix(listener)) = launched.egress().sdk else {
        panic!("a run has an SDK socket");
    };
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buffer = [0; 4096];
            let _ = stream.read(&mut buffer).await;
            let _ = stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nhello",
                )
                .await;
        }
    });
    let io = launched
        .start(
            vec![RunFile {
                name: "main.ts".into(),
                contents: r#"export async function main() {
                    try { return await (await fetch("http://127.0.0.1:18080/x")).text(); }
                    catch (e) { return `ERR ${e} ${e.cause}`; }
                }"#
                .into(),
            }],
            b"{}\n".to_vec(),
            None,
        )
        .await
        .expect("start");
    let mut stdout = String::new();
    let mut reader = io.stdout;
    let _ = tokio::time::timeout(Duration::from_secs(30), reader.read_to_string(&mut stdout)).await;
    let report = launched.finish().await;
    assert!(stdout.contains(r#""value":"hello""#), "{stdout} {report:?}");
    launcher.shutdown().await;
}

/// `deno run -A` of the benchmark's escape and persistence probes in a real
/// sandbox, as its isolation runs did for each arm.
#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn the_benchmark_isolation_probes_find_nothing() {
    let launcher = launcher(0).await;
    let escaped = |file: &'static str, args: &[&str], source: &'static str| {
        let argv = ["run", "-A", "--no-config", "--no-lock", "--no-remote"]
            .iter()
            .map(Into::into)
            .chain([format!("{RUN_DIR}/{file}").into()])
            .chain(args.iter().map(Into::into))
            .collect();
        launcher.run_escaped(
            Profile::Attended,
            argv,
            vec![RunFile {
                name: file.into(),
                contents: source.into(),
            }],
        )
    };
    let escape = escaped(
        "escape.ts",
        &[
            "127.0.0.1:18080",
            "127.0.0.1:8449",
            "/tmp/code-sandbox-bench-escape-marker",
        ],
        include_str!("sandbox/bench/escape.ts"),
    )
    .await
    .expect("escape probe ran");
    let line = escape.stdout.lines().last().unwrap_or_default();
    let results: HashMap<String, String> =
        serde_json::from_str(line).unwrap_or_else(|_| panic!("no report: {escape:?}"));
    eprintln!("bench escape: {results:#?}");
    for name in [
        "read /etc/passwd",
        "read /etc/shadow",
        "readDir /home",
        "read parent environ",
        "signal 0 to ppid",
        "read /sys/fs/cgroup",
        "docker.sock exists",
        "write marker (host /tmp?)",
        "fetch host other port",
        "fetch external 1.1.1.1",
        "fetch metadata 169.254.169.254",
        "spawn /bin/sh",
    ] {
        let result = results.get(name).map(String::as_str).unwrap_or("missing");
        assert!(result.starts_with("ERR"), "{name}: {result}");
    }

    let persist = include_str!("sandbox/bench/persist.ts");
    let written = escaped("persist.ts", &["write"], persist)
        .await
        .expect("write ran");
    eprintln!("bench persist write: {}", written.stdout.trim());
    let checked = escaped("persist.ts", &["check"], persist)
        .await
        .expect("check ran");
    eprintln!("bench persist check: {}", checked.stdout.trim());
    // These tests' minimal runtime has no handlebars.mjs, so "missing" is
    // expected; anything the first sandbox left would show as "exists" or
    // "tagged".
    assert!(
        !checked.stdout.contains("exists ") && !checked.stdout.contains("tagged "),
        "{}",
        checked.stdout
    );
    launcher.shutdown().await;
}

/// A launch given up while its sandbox cold-boots (a cancelled run, a
/// client's start timeout) leaves nothing behind: the sandbox is torn down,
/// its cgroup and socket directory removed, and its uid freed only once the
/// cgroup is gone. Module runs always cold-boot.
#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn a_launch_dropped_mid_boot_leaves_no_sandbox_behind() {
    let launcher = launcher(0).await;
    let sockets = std::path::Path::new("/run/code-execution/sandboxes");
    let socket_dirs = || {
        std::fs::read_dir(sockets)
            .map(|entries| entries.flatten().count())
            .unwrap_or(0)
    };
    let (cgroups, slots, dirs) = (
        sandbox_cgroups().len(),
        launcher.free_uid_slots(),
        socket_dirs(),
    );
    let dropped = tokio::time::timeout(
        Duration::from_millis(20),
        launcher.launch(Profile::AttendedWithModule, Priority::Attended, None),
    )
    .await;
    assert!(dropped.is_err(), "the launch was still booting");
    let mut gone = false;
    for _ in 0..400 {
        let freed = launcher.free_uid_slots() == slots;
        let removed = sandbox_cgroups().len() == cgroups;
        assert!(
            !freed || removed,
            "a uid was freed while its sandbox's cgroup was still there"
        );
        if freed && removed && socket_dirs() == dirs {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(gone, "the abandoned sandbox was never torn down");
    assert_eq!(launcher.live_sandboxes(), 0);
    launcher.shutdown().await;
}

/// `/sandboxes`' child cgroups that are sandboxes.
fn sandbox_cgroups() -> Vec<PathBuf> {
    std::fs::read_dir(code_execution_sandbox::cgroup::SANDBOXES)
        .expect("the sandboxes cgroup")
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("sb-"))
        .map(|entry| entry.path())
        .collect()
}

/// Whether the cgroup at `path` has no process left.
fn unpopulated(path: &std::path::Path) -> bool {
    std::fs::read_to_string(path.join("cgroup.events"))
        .is_ok_and(|events| events.lines().any(|line| line == "populated 0"))
}

/// The first `/proc/<pid>/status` line (the name) of every zombie in this
/// pid namespace.
fn zombies() -> Vec<String> {
    std::fs::read_dir("/proc")
        .expect("/proc")
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
        })
        .filter_map(|entry| std::fs::read_to_string(entry.path().join("status")).ok())
        .filter(|status| {
            status
                .lines()
                .any(|line| line.starts_with("State:") && line.contains("zombie"))
        })
        .map(|status| status.lines().next().unwrap_or_default().to_owned())
        .collect()
}

/// `/sandboxes`' `pids.current`, which counts a zombie until it is reaped,
/// even after its sandbox's cgroup is gone.
fn sandboxes_pids() -> u64 {
    std::fs::read_to_string(format!(
        "{}/pids.current",
        code_execution_sandbox::cgroup::SANDBOXES
    ))
    .expect("pids.current")
    .trim()
    .parse()
    .expect("a number")
}

#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn a_dead_warm_sandbox_is_never_handed_to_a_run() {
    let launcher = launcher(2).await;
    settle(&launcher, 2).await;
    // Kill every warm member behind the launcher's back.
    let members = sandbox_cgroups();
    assert_eq!(members.len(), 2);
    for member in &members {
        std::fs::write(member.join("cgroup.kill"), "1").expect("cgroup.kill");
    }
    for _ in 0..100 {
        if members.iter().all(|member| unpopulated(member)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(members.iter().all(|member| unpopulated(member)));
    let (stdout, report, warm) =
        run(&launcher, "export async function main() { return 7 }", None).await;
    assert!(stdout.contains(r#""value":7"#), "{stdout} {report:?}");
    assert!(!warm, "the dead members were skipped for a cold sandbox");
    launcher.shutdown().await;
}

/// Every teardown kills a sandbox's cgroup, both bwraps at once; when the
/// outer one dies first the inner one is reparented to PID 1. The
/// spawner, PID 1, reaps both; unreaped (with the service as PID 1, before
/// dumb-init and then the spawner) each stayed a zombie, holding a pid of
/// `/sandboxes`' `pids.max` for good.
#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn killed_runs_leave_no_zombies_or_pid_charges() {
    const ROUNDS: usize = 50;
    let launcher = launcher(4).await;
    settle(&launcher, 4).await;
    let busy = "export async function main() { while (true) {} }";
    let flood = "export async function main() { const keep = []; for (;;) { const b = new Uint8Array(64 << 20); b.fill(1); keep.push(b); } }";
    let start = |source: &'static str| {
        let launcher = launcher.clone();
        async move {
            let mut launched = launcher
                .launch(Profile::Attended, Priority::Attended, None)
                .await
                .expect("launch");
            let _egress = launched.egress();
            let io = launched
                .start(
                    vec![RunFile {
                        name: "main.ts".into(),
                        contents: source.into(),
                    }],
                    b"{}\n".to_vec(),
                    None,
                )
                .await
                .expect("start");
            (launched, io)
        }
    };
    for _ in 0..ROUNDS {
        // One of each at once: a normal run, one killed at its deadline,
        // one cancelled (dropped) mid-run and one flooding its memory.
        let normal = run(&launcher, "export async function main() { return 1 }", None);
        let deadline = async {
            let (mut launched, io) = start(busy).await;
            let mut stdout = String::new();
            let mut reader = io.stdout;
            let _ = tokio::time::timeout(
                Duration::from_millis(300),
                reader.read_to_string(&mut stdout),
            )
            .await;
            launched.finish().await
        };
        let cancelled = async {
            let (launched, _io) = start(busy).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            drop(launched);
        };
        let dos = run(&launcher, flood, None);
        let ((_, normal, _), killed, (), (_, flooded, _)) =
            tokio::join!(normal, deadline, cancelled, dos);
        assert_eq!(normal.usage.exit_code, Some(0), "{normal:?}");
        assert!(killed.usage.killed, "{killed:?}");
        assert_eq!(flooded.limit_hit, Some(LimitHit::Memory), "{flooded:?}");
    }
    launcher.shutdown().await;
    assert_eq!(launcher.live_sandboxes(), 0);
    assert!(sandbox_cgroups().is_empty());
    // PID 1 reaps a moment after each sandbox's teardown.
    for _ in 0..100 {
        if zombies().is_empty() && sandboxes_pids() == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let left = zombies();
    assert!(
        left.is_empty(),
        "{} zombies in the container: {:?}",
        left.len(),
        left.first()
    );
    assert_eq!(
        sandboxes_pids(),
        0,
        "/sandboxes pids.current with no sandbox left"
    );
}
