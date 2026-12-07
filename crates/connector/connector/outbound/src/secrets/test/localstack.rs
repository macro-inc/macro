//! A private LocalStack container for one test: KMS and Secrets Manager with
//! the real AWS SDK clients. Needs Docker and the `localstack/localstack:4`
//! image already pulled (never pulled silently).

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;

const IMAGE: &str = "localstack/localstack:4";
/// LocalStack prints this line once its services answer.
const READY: &str = "Ready.";
const STARTUP: Duration = Duration::from_secs(120);

/// Removed when dropped, including when an assertion fails.
pub(crate) struct LocalStack {
    container: String,
    pub(crate) endpoint: String,
}

impl LocalStack {
    pub(crate) async fn start() -> LocalStack {
        let container = docker(&[
            "run",
            "--detach",
            "--rm",
            "--pull=never",
            "--publish",
            "127.0.0.1::4566",
            "--env",
            "SERVICES=kms,secretsmanager",
            IMAGE,
        ]);
        let stack = LocalStack {
            endpoint: format!("http://{}", docker(&["port", &container, "4566/tcp"])),
            container,
        };

        // Follow the container's log until LocalStack says it is ready.
        let mut logs = Command::new("docker")
            .args(["logs", "--follow", &stack.container])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("docker logs");
        let stdout = logs.stdout.take().expect("piped stdout");
        let ready = tokio::task::spawn_blocking(move || {
            BufReader::new(stdout)
                .lines()
                .map_while(std::result::Result::ok)
                .any(|line| line.contains(READY))
        });
        let ready = tokio::time::timeout(STARTUP, ready).await;
        let _ = logs.kill();
        let _ = logs.wait();
        assert!(
            matches!(ready, Ok(Ok(true))),
            "LocalStack didn't print {READY:?} within {STARTUP:?}"
        );
        stack
    }

    pub(crate) async fn config(&self) -> aws_types::SdkConfig {
        macro_aws_config::local_aws_config(&self.endpoint).await
    }
}

impl Drop for LocalStack {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args(["rm", "--force", &self.container])
            .output();
    }
}

fn docker(args: &[&str]) -> String {
    let output = Command::new("docker")
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("this test needs Docker ({e}); see the outbound AGENTS.md"));
    assert!(
        output.status.success(),
        "docker {} failed (is {IMAGE} pulled? `docker pull {IMAGE}`): {}",
        args[0],
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}
