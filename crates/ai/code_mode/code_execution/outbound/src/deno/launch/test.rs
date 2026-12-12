use super::*;

fn sandbox(module: bool) -> Layout {
    Layout {
        run_dir: PathBuf::from("/sandbox/run"),
        types_dir: None,
        sdk_address: Some("127.0.0.1:18080".to_owned()),
        module_address: module.then(|| "127.0.0.1:18081".to_owned()),
    }
}

fn strings(argv: Vec<OsString>) -> Vec<String> {
    argv.into_iter()
        .map(|arg| arg.into_string().expect("utf-8"))
        .collect()
}

const DENY: [&str; 6] = [
    "--deny-write",
    "--deny-env",
    "--deny-run",
    "--deny-ffi",
    "--deny-sys",
    "--deny-import",
];

fn run_argv(npm: &str, net: &str) -> Vec<String> {
    let mut argv = vec![
        "run",
        "--no-prompt",
        "--no-config",
        "--no-lock",
        "--no-remote",
        npm,
    ];
    argv.extend(DENY);
    argv.extend([
        net,
        "--allow-read=/sandbox/run",
        "--import-map=/sandbox/run/imports.json",
        "--v8-flags=--max-old-space-size=128,--jitless",
        "/sandbox/run/bootstrap.mjs",
    ]);
    argv.into_iter().map(str::to_owned).collect()
}

#[test]
fn attended_and_unattended_reach_only_the_forwarder() {
    let expected = run_argv("--no-npm", "--allow-net=127.0.0.1:18080");
    for profile in [Profile::Attended, Profile::Unattended] {
        assert_eq!(strings(deno_argv(profile, &sandbox(false), 128)), expected);
    }
}

#[test]
fn a_module_adds_its_proxy_and_worker_options() {
    assert_eq!(
        strings(deno_argv(Profile::AttendedWithModule, &sandbox(true), 128)),
        run_argv(
            "--unstable-worker-options",
            "--allow-net=127.0.0.1:18080,127.0.0.1:18081"
        )
    );
}

#[test]
fn a_module_address_without_the_module_profile_is_not_reachable() {
    let argv = strings(deno_argv(Profile::Attended, &sandbox(true), 128));
    assert!(argv.contains(&"--allow-net=127.0.0.1:18080".to_owned()));
}

#[test]
fn no_destination_denies_the_network() {
    let layout = Layout {
        sdk_address: None,
        ..sandbox(false)
    };
    let argv = strings(deno_argv(Profile::Attended, &layout, 128));
    assert!(argv.contains(&"--deny-net".to_owned()));
    assert!(!argv.iter().any(|arg| arg.starts_with("--allow-net")));
}

#[test]
fn check_runs_offline_against_the_types_config() {
    let layout = Layout {
        run_dir: PathBuf::from("/sandbox/run"),
        types_dir: Some(PathBuf::from("/sandbox/types")),
        sdk_address: None,
        module_address: None,
    };
    assert_eq!(
        strings(deno_argv(Profile::Check, &layout, 128)),
        [
            "check",
            "--quiet",
            "--config=/sandbox/types/check.json",
            "--no-lock",
            "--no-remote",
            "--no-npm",
            "--unstable-sloppy-imports",
            "--import-map=/sandbox/run/imports.json",
        ]
    );
}

#[test]
fn run_profile_follows_the_program() {
    assert_eq!(Profile::for_run(true, false), Profile::Unattended);
    assert_eq!(Profile::for_run(false, true), Profile::AttendedWithModule);
    assert_eq!(Profile::for_run(false, false), Profile::Attended);
}

#[test]
fn a_check_has_no_runtime_files_and_a_module_its_worker() {
    let names = |profile| -> Vec<String> {
        runtime_files(profile)
            .into_iter()
            .map(|file| file.name)
            .collect()
    };
    assert!(names(Profile::Check).is_empty());
    let attended = names(Profile::Attended);
    for name in [
        "bootstrap.mjs",
        "sdk.mjs",
        "handlebars.mjs",
        "timers.mjs",
        "unavailable.mjs",
        "plain.mjs",
        "backstop.mjs",
        "kinds.json",
        "imports.json",
    ] {
        assert!(attended.iter().any(|file| file == name), "{name}");
    }
    assert!(!attended.iter().any(|file| file.starts_with("module_")));
    let module = names(Profile::AttendedWithModule);
    assert!(module.iter().any(|file| file == "module_host.mjs"));
    assert!(module.iter().any(|file| file == "module_setup.mjs"));
}

#[test]
fn an_unattended_run_maps_no_handlebars() {
    let map = |profile| {
        runtime_files(profile)
            .into_iter()
            .find(|file| file.name == "imports.json")
            .unwrap()
            .contents
    };
    assert!(map(Profile::Attended).contains("\"handlebars\""));
    assert!(!map(Profile::Unattended).contains("\"handlebars\""));
}

#[test]
fn file_names_stay_in_the_run_directory() {
    for valid in [
        "main.ts",
        "module_config.json",
        "step_0.ts",
        "context.global.ts",
    ] {
        assert!(valid_file_name(valid), "{valid}");
    }
    for invalid in ["", ".hidden", "../x.ts", "a/b.ts", "/etc/passwd", "-x"] {
        assert!(!valid_file_name(invalid), "{invalid}");
    }
}
