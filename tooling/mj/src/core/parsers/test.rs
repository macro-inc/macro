use std::path::Path;

use crate::core::parsers;
use crate::core::report::CacheCounts;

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
        parsers::kache_counts(events, Path::new("/w/macro")),
        CacheCounts {
            hits: 2,
            misses: 1,
            uncached: 1,
            errors: 1,
            partial: false,
        }
    );
}

#[test]
fn parses_just_declarations() {
    let justfile = "set shell := ['bash']\nimport 'tooling/just/vars.just'\n[private]\nmod rust 'tooling/just/rust.just'\nmod? web \"apps/web\" # app\nmod seed\n  mod indented\nmodule := 'x'\nmod arg:\nalias clippy := rust::clippy\nimport? \"x.just\"\n";
    let declarations = parsers::just_declarations(justfile);
    assert_eq!(
        declarations.modules,
        vec![
            parsers::JustModule {
                name: "rust",
                path: Some("tooling/just/rust.just")
            },
            parsers::JustModule {
                name: "web",
                path: Some("apps/web")
            },
            parsers::JustModule {
                name: "seed",
                path: None
            },
        ]
    );
    assert_eq!(
        declarations.imports,
        vec!["tooling/just/vars.just", "x.just"]
    );
    assert_eq!(declarations.aliases, vec![("clippy", "rust::clippy")]);
}
