use super::*;

/// Runs `program` with bash in an empty directory, with a local endpoint in
/// place of `https://github.com/` (also `$TEST_URL`) and `GH_TOKEN` set to
/// `test-token`, and returns the `Authorization` headers of the first request
/// Git sends there. The endpoint records the request, then rejects it:
/// repository objects are irrelevant to this transport test.
pub(crate) fn authorization_sent(program: &str, env: &[(&str, &str)]) -> Vec<String> {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::process::Command;

    let repo = tempfile::tempdir().expect("temporary checkout");
    let listener = TcpListener::bind("127.0.0.1:0").expect("local HTTP endpoint");
    let url = format!(
        "http://{}/",
        listener.local_addr().expect("endpoint address")
    );
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().expect("Git HTTP request");
        socket
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .expect("request timeout");
        let mut headers = Vec::new();
        for line in BufReader::new(&socket).lines() {
            let line = line.expect("HTTP request line");
            if line.is_empty() {
                break;
            }
            if line.to_ascii_lowercase().starts_with("authorization:") {
                headers.push(line);
            }
        }
        socket
            .write_all(
                b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .expect("reject request after capturing headers");
        sender.send(headers).expect("send captured headers");
    });
    let output = Command::new("bash")
        .arg("-c")
        .arg(program.replace("https://github.com/", &url))
        .current_dir(repo.path())
        .env_remove("BASH_ENV")
        .env("TEST_URL", &url)
        .env("GH_TOKEN", "test-token")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("NO_PROXY", "127.0.0.1")
        .envs(env.iter().copied())
        .output()
        .expect("run the fetch");
    assert!(!output.status.success(), "fixture rejects the fetch");
    receiver
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap_or_else(|error| {
            panic!(
                "Git must send an HTTP request: {error}; stderr: {}",
                String::from_utf8_lossy(&output.stderr)
            )
        })
}

/// What Git sends for `GH_TOKEN=test-token`.
pub(crate) const TEST_TOKEN_AUTHORIZATION: &str =
    "AUTHORIZATION: basic eC1hY2Nlc3MtdG9rZW46dGVzdC10b2tlbg==";

#[test]
fn namespace_sccache_masks_credentials_before_exporting_them() {
    let step = configure_namespace_sccache("test-cache");
    let condition = step
        .value
        .if_condition
        .as_ref()
        .expect("Namespace sccache credentials should be limited to trusted refs");
    let run = step
        .value
        .run
        .expect("Namespace sccache setup should be a run step");

    let mask = run
        .find("echo \"::add-mask::$v\"")
        .expect("credential values should be registered with GitHub's log masker");
    let export = run
        .find("cat \"$env_file\" >> \"$GITHUB_ENV\"")
        .expect("the generated sccache environment should be exported");

    assert!(mask < export, "credentials must be masked before export");
    assert!(run.contains("*TOKEN*|*SECRET*|*PASSWORD*"));
    assert!(run.contains("mktemp \"$RUNNER_TEMP/namespace-sccache.XXXXXX\""));
    assert!(run.contains("trap 'rm -f \"$env_file\"' EXIT"));
    assert!(run.contains("nsc cache sccache setup --cache_name test-cache"));
    assert!(
        condition
            .0
            .contains("github.event.pull_request.head.repo.full_name")
    );
    assert!(condition.0.contains("github.repository"));
}

#[test]
fn named_dev_shell_passes_the_flake_attribute() {
    let step = setup_dev_shell_named("agent-daemon");
    let with = step.value.with.expect("named shell should set with.shell");
    assert_eq!(
        with.0.get("shell").and_then(|value| value.as_str()),
        Some("agent-daemon")
    );
}

#[test]
fn default_dev_shell_does_not_pass_a_shell_input() {
    let step = setup_dev_shell();
    assert!(
        step.value.with.is_none(),
        "unspecified shell must keep the action default so other workflows stay unchanged"
    );
}

#[test]
fn namespace_sccache_allows_a_slow_backend_check_at_startup() {
    let run = configure_namespace_sccache("test-cache")
        .value
        .run
        .expect("Namespace sccache setup should be a run step");

    let write = run
        .find("echo 'server_startup_timeout_ms = 60000' > \"$sccache_conf\"")
        .expect("the startup limit should be written to a config file");
    let export = run
        .find("echo \"SCCACHE_CONF=$sccache_conf\" >> \"$GITHUB_ENV\"")
        .expect("later steps should read the config file");
    let stop = run
        .find("sccache --stop-server")
        .expect("the server should restart with the new backend");

    assert!(write < export && export < stop);
}

/// PR jobs write the `node_modules` kept on the volume, and `bun install` trusts
/// whatever versions it finds there, so only jobs that hold no more than a PR
/// check may mount it: the web PR checks and the web test suites `main_tests`
/// calls without secrets; never a deploy, nor the web Build, which deploys the
/// preview.
#[test]
fn only_pr_checks_mount_the_node_modules_volume() {
    for workflow in crate::workflows::WORKFLOWS {
        let yaml = (workflow.render_yaml)().expect("workflow renders");
        let root: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("workflow parses");
        let jobs = root["jobs"].as_mapping().expect("jobs");
        for (id, job) in jobs {
            let id = id.as_str().unwrap_or_default();
            let mounts = serde_yaml::to_string(job)
                .expect("job serializes")
                .contains(&vars::node_modules_volume_dir());
            let allowed = (workflow.file_name == "web-app-check-main.yml" && id != "build")
                || workflow.file_name == "web-app-tests.yml";
            assert!(
                !mounts || allowed,
                "{} job {id} mounts the PR-written node_modules",
                workflow.file_name
            );
        }
    }
}

/// Stands in for `nsc artifact download <key> <dest>` over a directory of
/// uploads. A missing key answers the way the real CLI does; a `<key>.error`
/// file makes that key fail some other way.
const FAKE_NSC: &str = r#"#!/usr/bin/env bash
set -euo pipefail
[[ "$1 $2" == "artifact download" ]] || { echo "unexpected: $*" >&2; exit 2; }
key=$3 dest=$4
echo "$key" >> "$FAKE_NSC_STORE/calls"
if [[ -f "$FAKE_NSC_STORE/$key" ]]; then
  cp "$FAKE_NSC_STORE/$key" "$dest"
elif [[ -f "$FAKE_NSC_STORE/$key.error" ]]; then
  cat "$FAKE_NSC_STORE/$key.error" >&2
  exit 1
else
  printf '\n========================================\nFailed: %s not found in namespace "main"\n========================================\n\nSee https://namespace.so/docs for more help.\n' "$key" >&2
  exit 1
fi
"#;

struct Download {
    succeeded: bool,
    output: String,
    calls: Vec<String>,
    handoff: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

/// Runs a generated "Download handoff artifacts" step as the given attempt of
/// run 7, for service `svc`, over `uploads` (key → contents).
fn run_download(
    step: &serde_json::Value,
    attempt: u8,
    has_binaries: bool,
    has_lambdas: bool,
    uploads: &[(&str, &str)],
) -> Download {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("store");
    let bin = dir.path().join("bin");
    let temp = dir.path().join("runner-temp");
    for path in [&store, &bin, &temp] {
        std::fs::create_dir_all(path).unwrap();
    }
    for (key, contents) in uploads {
        let path = store.join(key);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    let nsc = bin.join("nsc");
    std::fs::write(&nsc, FAKE_NSC).unwrap();
    std::fs::set_permissions(&nsc, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

    // A clean environment so the stand-in wins: CI's Nix dev shell sets
    // `BASH_ENV`, which would put the runner's real `nsc` back in front.
    let output = std::process::Command::new("bash")
        .arg("-c")
        .arg(step["run"].as_str().unwrap())
        .env_clear()
        .env(
            "PATH",
            std::env::join_paths(
                std::iter::once(bin.clone())
                    .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
            )
            .unwrap(),
        )
        .env("FAKE_NSC_STORE", &store)
        .env("RUNNER_TEMP", &temp)
        .env("RUN_ID", "7")
        .env("RUN_ATTEMPT", attempt.to_string())
        .env("SERVICE", "svc")
        .env("HAS_BINARIES", has_binaries.to_string())
        .env("HAS_LAMBDAS", has_lambdas.to_string())
        .output()
        .unwrap();
    let calls = std::fs::read_to_string(store.join("calls"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    Download {
        succeeded: output.status.success(),
        output: format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
        calls,
        handoff: temp.join("handoff"),
        _dir: dir,
    }
}

/// Every deploy job's download step, as rendered.
fn rendered_download_steps() -> Vec<(&'static str, serde_json::Value)> {
    [
        (
            "deploy_all_services",
            crate::workflows::deploy_all_services::deploy_all_services(),
            "deploy-services",
            "${{ matrix.service }}",
        ),
        (
            "reusable_deploy_service",
            crate::workflows::reusable_deploy_service::reusable_deploy_service(),
            "deploy",
            "${{ inputs.service-name }}",
        ),
    ]
    .into_iter()
    .map(|(name, workflow, job, service)| {
        let workflow = serde_json::to_value(workflow).unwrap();
        let step = workflow["jobs"][job]["steps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|step| step["name"] == "Download handoff artifacts")
            .unwrap()
            .clone();
        assert_eq!(step["env"]["RUN_ID"], "${{ github.run_id }}", "{name}");
        assert_eq!(
            step["env"]["RUN_ATTEMPT"], "${{ github.run_attempt }}",
            "{name}"
        );
        assert_eq!(step["env"]["SERVICE"], service, "{name}");
        (name, step)
    })
    .collect()
}

const BINARIES_1: &str = "handoff/7-1/svc/prebuilt-binaries.tar.gz";
const BINARIES_2: &str = "handoff/7-2/svc/prebuilt-binaries.tar.gz";
const BINARIES_3: &str = "handoff/7-3/svc/prebuilt-binaries.tar.gz";
const LAMBDAS_2: &str = "handoff/7-2/svc/lambda-artifacts.tar.gz";
const LAMBDAS_3: &str = "handoff/7-3/svc/lambda-artifacts.tar.gz";

#[test]
fn a_rerun_of_failed_jobs_deploys_the_builds_an_earlier_attempt_uploaded() {
    for (name, step) in rendered_download_steps() {
        // Attempt 1 built everything; only the deploy side is re-run.
        let run = run_download(&step, 3, true, false, &[(BINARIES_1, "attempt 1")]);
        assert!(run.succeeded, "{name}: {}", run.output);
        assert_eq!(run.calls, [BINARIES_3, BINARIES_2, BINARIES_1], "{name}");
        assert_eq!(
            std::fs::read_to_string(run.handoff.join("prebuilt-binaries.tar.gz")).unwrap(),
            "attempt 1",
            "{name}"
        );
        assert!(
            run.output.contains(&format!("Using {BINARIES_1}")),
            "{name}"
        );
    }
}

#[test]
fn the_newest_attempt_that_uploaded_wins() {
    for (name, step) in rendered_download_steps() {
        // Binaries rebuilt on attempt 2, lambdas on attempt 3.
        let run = run_download(
            &step,
            3,
            true,
            true,
            &[
                (BINARIES_1, "attempt 1"),
                (BINARIES_2, "attempt 2"),
                (LAMBDAS_2, "attempt 2"),
                (LAMBDAS_3, "attempt 3"),
            ],
        );
        assert!(run.succeeded, "{name}: {}", run.output);
        assert_eq!(run.calls, [BINARIES_3, BINARIES_2, LAMBDAS_3], "{name}");
        let read = |file| std::fs::read_to_string(run.handoff.join(file)).unwrap();
        assert_eq!(read("prebuilt-binaries.tar.gz"), "attempt 2", "{name}");
        assert_eq!(read("lambda-artifacts.tar.gz"), "attempt 3", "{name}");
    }
}

#[test]
fn a_first_attempt_reads_only_its_own_uploads() {
    for (name, step) in rendered_download_steps() {
        let run = run_download(&step, 1, false, true, &[]);
        assert!(!run.succeeded, "{name}");
        assert_eq!(
            run.calls,
            ["handoff/7-1/svc/lambda-artifacts.tar.gz"],
            "{name}"
        );
        assert!(
            run.output
                .contains("::error::No attempt of run 7 has svc/lambda-artifacts.tar.gz"),
            "{name}: {}",
            run.output
        );
    }
}

#[test]
fn a_download_that_fails_for_another_reason_does_not_fall_back() {
    let quoting = format!(
        "Failed: connection reset after: Failed: {BINARIES_2} not found in namespace \"main\""
    );
    for (name, step) in rendered_download_steps() {
        let error = format!("{BINARIES_2}.error");
        for message in ["Failed: connection reset", quoting.as_str()] {
            let run = run_download(
                &step,
                2,
                true,
                false,
                &[(BINARIES_1, "attempt 1"), (&error, message)],
            );
            assert!(!run.succeeded, "{name}: {message}");
            assert_eq!(run.calls, [BINARIES_2], "{name}: {message}");
            assert!(run.output.contains(message), "{name}");
            assert!(
                run.output
                    .contains(&format!("::error::Could not download {BINARIES_2}")),
                "{name}: {}",
                run.output
            );
        }
    }
}
