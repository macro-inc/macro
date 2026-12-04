use std::ffi::OsString;
use std::path::Path;
use std::time::{Duration, Instant};

use clap::Parser;

use crate::cli::Cli;
use crate::export::{ExportError, Exporter, METRICS_PATH};
use crate::identity::{self, Agent};
use crate::kache;
use crate::key::{self, Key};
use crate::parsers;
use crate::run::{Ending, Executor, Job, LocalExecutor};
use crate::trace::{self, SpanContext};

fn os(arguments: &[&str]) -> Vec<OsString> {
    arguments.iter().map(OsString::from).collect()
}

#[test]
fn cli_takes_name_labels_and_the_command_after_double_dash() {
    let cli = Cli::try_parse_from(os(&[
        "mj",
        "--name",
        "full-cargo-check",
        "--label",
        "profile=dev",
        "--",
        "cargo",
        "check",
        "--name",
    ]))
    .unwrap();

    assert_eq!(cli.name, Some(Key::parse("full-cargo-check").unwrap()));
    assert_eq!(cli.labels, vec![("profile".to_string(), "dev".to_string())]);
    assert_eq!(cli.command, os(&["cargo", "check", "--name"]));
}

#[test]
fn cli_rejects_unbounded_names_and_labels() {
    assert!(Cli::try_parse_from(os(&["mj", "--name", "Has Spaces", "--", "true"])).is_err());
    assert!(Cli::try_parse_from(os(&["mj", "--name", "-leading", "--", "true"])).is_err());
    assert!(Cli::try_parse_from(os(&["mj", "--label", "novalue", "--", "true"])).is_err());
    assert!(Cli::try_parse_from(os(&["mj", "--label", "Key=v", "--", "true"])).is_err());
    assert!(Cli::try_parse_from(os(&["mj", "--name", "x"])).is_err());
}

#[test]
fn derives_a_bounded_key_from_the_command() {
    assert_eq!(
        Key::derive(&os(&["cargo", "+nightly", "test", "-p", "soup"])).as_str(),
        "cargo-test"
    );
    assert_eq!(
        Key::derive(&os(&["bun", "run", "build"])).as_str(),
        "bun-run"
    );
    assert_eq!(
        Key::derive(&os(&[
            "/nix/store/abc-cargo/bin/Cargo",
            "--locked",
            "build"
        ]))
        .as_str(),
        "cargo-build"
    );
    assert_eq!(
        Key::derive(&os(&["./scripts/build.sh", "/tmp/out", "A=1"])).as_str(),
        "build.sh"
    );
    assert_eq!(
        Key::derive(&os(&["echo", "a sentence with spaces", "UPPER", "--flag"])).as_str(),
        "echo"
    );
}

#[test]
fn package_label_is_one_shape_valid_package_or_a_fixed_word() {
    assert_eq!(
        key::package(&os(&["cargo", "test", "-p", "soup"])),
        Some("soup".to_string())
    );
    assert_eq!(
        key::package(&os(&["cargo", "test", "-psoup"])),
        Some("soup".to_string())
    );
    assert_eq!(
        key::package(&os(&["cargo", "test", "--package=agent_session"])),
        Some("agent_session".to_string())
    );
    assert_eq!(
        key::package(&os(&["cargo", "test", "-p", "a", "--package", "b"])),
        Some("multiple".to_string())
    );
    assert_eq!(
        key::package(&os(&["cargo", "test", "-p", "a b/c"])),
        Some("other".to_string())
    );
    assert_eq!(key::package(&os(&["cargo", "test", "--", "-p", "x"])), None);
    assert_eq!(
        key::package(&os(&["cargo", "check", "--profile", "dev"])),
        None
    );
}

#[test]
fn recipe_is_the_first_plain_argument_of_just() {
    assert_eq!(
        identity::recipe_from_just_args(&os(&["just", "check", "full"])),
        Some("check".to_string())
    );
    assert_eq!(
        identity::recipe_from_just_args(&os(&[
            "just",
            "-f",
            "justfile",
            "--set",
            "x",
            "1",
            "X=2",
            "rust-check"
        ])),
        Some("rust-check".to_string())
    );
    assert_eq!(
        identity::recipe_from_just_args(&os(&["just", "apps/web/build-wasm"])),
        Some("apps/web/build-wasm".to_string())
    );
    assert_eq!(
        identity::recipe_from_just_args(&os(&["just", "--list"])),
        None
    );
}

#[test]
fn detects_agents_from_their_environment() {
    let env_of = |pairs: &'static [(&'static str, &'static str)]| {
        move |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        }
    };

    assert_eq!(
        Agent::detect(env_of(&[("AI_AGENT", "claude-code_2-1-322_agent")])),
        Agent::ClaudeCode
    );
    assert_eq!(
        Agent::detect(env_of(&[("AI_AGENT", "something-new")])),
        Agent::Other
    );
    assert_eq!(
        Agent::detect(env_of(&[("CLAUDECODE", "1")])),
        Agent::ClaudeCode
    );
    assert_eq!(
        Agent::detect(env_of(&[("CODEX_SANDBOX", "seatbelt")])),
        Agent::Codex
    );
    assert_eq!(
        Agent::detect(env_of(&[("CURSOR_AGENT", "1")])),
        Agent::Cursor
    );
    assert_eq!(Agent::detect(env_of(&[("CLAUDECODE", "")])), Agent::Human);
    assert_eq!(Agent::detect(env_of(&[])), Agent::Human);
}

#[test]
fn parses_cgroup_and_proc_files() {
    let cpu = parsers::space_separated_values(
        "usage_usec 3000\nuser_usec 2000\nsystem_usec 1000\nnr_periods 0\n",
    );
    assert_eq!(parsers::value_of(&cpu, "user_usec"), Some(2000));
    assert_eq!(parsers::value_of(&cpu, "system_usec"), Some(1000));

    let io = "259:0 rbytes=4096 wbytes=8192 rios=1 wios=2 dbytes=0 dios=0\n8:0 rbytes=1 wbytes=2 rios=0 wios=0\n";
    assert_eq!(parsers::io_stat_bytes(io), (4097, 8194));

    let pressure = "some avg10=0.00 avg60=1.50 avg300=0.10 total=123456\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=99\n";
    assert_eq!(parsers::pressure_some_total_us(pressure), Some(123456));

    let cgroup =
        "12:pids:/legacy\n0::/user.slice/user-1000.slice/app.slice/mj-cargo-test-1a2b3c4d.scope\n";
    assert_eq!(
        parsers::unified_cgroup_path(cgroup),
        Some("/user.slice/user-1000.slice/app.slice/mj-cargo-test-1a2b3c4d.scope")
    );

    let stat = "4242 (weird) name) S 17 4242 4242 0 -1 4194560";
    assert_eq!(parsers::parent_pid_from_stat(stat), Some(17));

    let meminfo = "MemTotal:       65536 kB\nMemFree:        1024 kB\n";
    assert_eq!(
        parsers::value_of(&parsers::colon_separated_values(meminfo), "MemTotal"),
        Some(65536 * 1024)
    );

    let config =
        "[cache]\nlocal_max_size = \"300GB\"\nlocal_store = \"/home/someone/.cache/kache\"\n";
    assert_eq!(
        parsers::kache_local_store(config),
        Some("/home/someone/.cache/kache")
    );
}

#[test]
fn counts_kache_results_for_this_worktree_only() {
    let events = r#"{"ts":"t","crate_name":"a","root":"/w/macro","result":"local_hit"}
{"ts":"t","crate_name":"b","root":"/w/macro","result":"remote_hit"}
{"ts":"t","crate_name":"c","root":"/w/macro/tooling/mj","result":"miss"}
{"ts":"t","crate_name":"d","root":"/w/macro","result":"passthrough"}
{"ts":"t","crate_name":"e","root":"/w/macro","result":"error"}
{"ts":"t","crate_name":"f","root":"/w/macro-other","result":"miss"}
{"event":"heartbeat","crate_name":"g","root":"/w/macro","pid":1}
not json
"#;

    assert_eq!(
        kache::count(events, Path::new("/w/macro")),
        kache::CacheCounts {
            hits: 2,
            misses: 1,
            uncached: 1,
            errors: 1,
            partial: false,
        }
    );
}

#[test]
fn a_child_span_joins_the_trace_in_traceparent() {
    let parent = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
    let span = SpanContext::start(Some(parent));

    assert_eq!(span.trace_id, "4bf92f3577b34da6a3ce929d0e0e4736");
    assert_eq!(span.parent_span_id.as_deref(), Some("00f067aa0ba902b7"));
    assert_eq!(span.span_id.len(), 16);
    assert_eq!(
        span.traceparent(),
        format!("00-4bf92f3577b34da6a3ce929d0e0e4736-{}-01", span.span_id)
    );

    let root = SpanContext::start(Some(
        "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
    ));
    assert_eq!(root.parent_span_id, None);
    assert_eq!(trace::parse_traceparent("garbage"), None);
}

fn run_shell(script: &str) -> Ending {
    let command = os(&["sh", "-c", script]);
    let job = Job {
        command: &command,
        environment: vec![],
        removed_environment: &[],
    };
    LocalExecutor.run(&job).ending
}

#[test]
fn passes_exit_codes_and_signals_through() {
    assert_eq!(run_shell("exit 0").exit_code(), 0);
    assert_eq!(run_shell("exit 7").exit_code(), 7);
    assert_eq!(run_shell("kill -TERM $$"), Ending::Signalled(libc::SIGTERM));
    assert_eq!(run_shell("kill -TERM $$").exit_code(), 143);
    assert_eq!(run_shell("kill -KILL $$").exit_code(), 137);

    let missing = os(&["mj-test-no-such-program"]);
    let job = Job {
        command: &missing,
        environment: vec![],
        removed_environment: &[],
    };
    assert_eq!(LocalExecutor.run(&job).ending, Ending::NotStarted(127));
}

#[test]
fn an_unreachable_collector_costs_one_budget_then_nothing() {
    let state = tempfile::tempdir().unwrap();
    // A non-routable address: the connection hangs until the budget ends.
    let exporter = Exporter::with("http://10.255.255.1:4318", state.path());

    let started = Instant::now();
    let pending = exporter
        .send(vec![(METRICS_PATH, serde_json::json!({}))])
        .unwrap();
    let result = exporter.finish(pending);
    let elapsed = started.elapsed();
    assert!(result.is_err());
    assert!(elapsed < Duration::from_millis(250), "took {elapsed:?}");

    let started = Instant::now();
    assert!(matches!(
        exporter.send(vec![(METRICS_PATH, serde_json::json!({}))]),
        Err(ExportError::BackingOff)
    ));
    assert!(started.elapsed() < Duration::from_millis(5));
}

#[test]
fn a_limited_enclosing_cgroup_is_kept() {
    let root = tempfile::tempdir().unwrap();
    let user = root.path().join(format!(
        "{}1000.service",
        crate::scope::USER_INSTANCE_PREFIX
    ));
    let scope = user.join("app.slice").join("run-capped.scope");
    let inner = scope.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(user.join("memory.max"), "8589934592\n").unwrap();
    std::fs::write(inner.join("memory.max"), "max\n").unwrap();
    std::fs::write(inner.join("cpu.max"), "max 100000\n").unwrap();

    assert_eq!(crate::scope::enclosing_limit(inner.to_str().unwrap()), None);

    std::fs::write(scope.join("memory.max"), "4294967296\n").unwrap();
    assert_eq!(
        crate::scope::enclosing_limit(inner.to_str().unwrap()),
        Some(format!("{} memory.max=4294967296", scope.display()))
    );
}
