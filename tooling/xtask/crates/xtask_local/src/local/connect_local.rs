//! Macro Connect next to a local stack (`CONNECT_LOCAL=true`).
//!
//! Connect and its mock vendors run as host processes
//! (`connect/tooling/local.sh up`, started for a stack by
//! `cargo x connect-for-stack`), not as containers: each mock binds an
//! ephemeral loopback port and sends the browser there, which a container
//! could not publish. The stack points Connect's two consumers,
//! `agent_harness_service` and `document_storage_service`, at it through
//! `OVERRIDE_CONNECT_API_URL`, with a fixed local customer key.
//!
//! A Caddy sidecar, [`SERVICE`], stands between them. It forwards
//! `https://connect-local:8443` to Connect on the host, because the agent's
//! egress sends a credential (the Connect MCP calls) only over TLS; its
//! certificate is signed by the development CA, which the consumers trust
//! for this. It also answers the consumers' PostHog flag reads with the
//! `macro-connect` rollout flag on.
//!
//! The switch is opt-in and local only; without it nothing here changes the
//! stack.

use std::collections::BTreeMap;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use docker_compose_types as dct;
use indexmap::IndexMap;

use super::Mode;
use super::gen_compose::{CADDY_IMAGE, kv, net_aliases};
use super::instance::{Instance, Port};

/// The env var that turns local Connect on, set to `true` in the resolved
/// env (Doppler, `--env-file` or the process env).
pub const SWITCH: &str = "CONNECT_LOCAL";
/// The services that call Connect.
pub const CONSUMERS: [&str; 2] = ["agent_harness_service", "document_storage_service"];
/// The Caddy sidecar: Connect over TLS, and the flags stub. Also its name
/// on the services network and in its certificate.
pub const SERVICE: &str = "connect-local";
/// The customer key the stack sends and the local Connect seeds. A local
/// fixture in the shape Connect accepts (`ck_<uuid>_<43 characters>`), valid
/// nowhere but a Connect started for a local stack.
pub const CUSTOMER_KEY: &str =
    "ck_00000000-0000-4000-8000-00000000c0de_local-connect-customer-key-not-a-secret-000";
/// The name the local Connect gives the stack's customer.
const CUSTOMER_NAME: &str = "macro-local";
/// The sidecar's listeners: PostHog's flags over HTTP, Connect over TLS.
const FLAGS_PORT: u16 = 8080;
const CONNECT_TLS_PORT: u16 = 8443;
/// The PostHog project key the consumers send the stub; any non-blank value.
const FLAGS_PROJECT_KEY: &str = "local-posthog-project-key";
/// The development CA, which signs the sidecar's certificate.
const CA_FILE: &str = "infra/local/certs/ca.pem";
/// Where the consumers find it: a directory of its own, read on top of the
/// image's bundle (`SSL_CERT_DIR` and `SSL_CERT_FILE` replace the system
/// store, so both are named).
const CA_DIR_MOUNT: &str = "/etc/connect-local-ca";
const SYSTEM_BUNDLE: &str = "/etc/ssl/certs/ca-certificates.crt";

/// Whether this stack runs against a local Connect: a local stack whose
/// resolved env sets the switch to `true`.
pub fn enabled(mode: Mode, env: &BTreeMap<String, String>) -> bool {
    mode == Mode::Local && env.get(SWITCH).is_some_and(|value| value == "true")
}

/// The stack env that sends the consumers to the local Connect through the
/// sidecar. Every service gets it through the shared env file; only the
/// consumers read it.
pub fn env() -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            "OVERRIDE_CONNECT_API_URL".to_string(),
            format!("https://{SERVICE}:{CONNECT_TLS_PORT}"),
        ),
        ("CONNECT_CUSTOMER_KEY".to_string(), CUSTOMER_KEY.to_string()),
    ])
}

/// The sidecar's certificate and key, per instance.
fn certs_dir(instance: &Instance) -> PathBuf {
    instance.artifact_dir().join("connect-local/certs")
}

/// Issue the sidecar's certificate (for [`SERVICE`]) from the development CA.
pub fn issue_certificate(instance: &Instance) -> Result<()> {
    let output = Command::new("bash")
        .arg(super::repo_root().join("infra/local/certs/issue-host.sh"))
        .arg(certs_dir(instance))
        .arg(SERVICE)
        .output()
        .context("issuing the local Connect sidecar's certificate")?;
    ensure!(
        output.status.success(),
        "issuing the local Connect sidecar's certificate: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

/// Add the sidecar, and point the consumers' flag reads at it and their
/// TLS trust at the development CA. The consumers' other PostHog flags read
/// as off.
pub fn add_to_compose(
    services: &mut IndexMap<String, Option<dct::Service>>,
    instance: &Instance,
) -> Result<()> {
    let flags_host = format!("http://{SERVICE}:{FLAGS_PORT}");
    let ca_dir = format!("{CA_DIR_MOUNT}/");
    for name in CONSUMERS {
        let service = services
            .get_mut(name)
            .and_then(Option::as_mut)
            .with_context(|| format!("{name} calls Connect but is not in the stack"))?;
        let dct::Environment::KvPair(environment) = &mut service.environment else {
            bail!("{name}'s environment must be a key-value map");
        };
        for (key, value) in [
            ("POSTHOG_HOST", flags_host.as_str()),
            ("POSTHOG_API_KEY", FLAGS_PROJECT_KEY),
            ("SSL_CERT_FILE", SYSTEM_BUNDLE),
            ("SSL_CERT_DIR", CA_DIR_MOUNT),
        ] {
            environment.insert(
                key.to_string(),
                Some(dct::SingleValue::String(value.to_string())),
            );
        }
        service.volumes.push(dct::Volumes::Simple(format!(
            "{}:{ca_dir}ca.pem:ro",
            super::repo_root().join(CA_FILE).display()
        )));
    }
    services.insert(
        SERVICE.to_string(),
        Some(dct::Service {
            image: Some(CADDY_IMAGE.to_string()),
            environment: kv(&[("CONNECT_PORT", &instance.port(Port::Connect).to_string())]),
            extra_hosts: vec!["host.docker.internal:host-gateway".to_string()],
            volumes: vec![
                dct::Volumes::Simple(format!(
                    "{}:/etc/caddy/Caddyfile:ro",
                    super::repo_root()
                        .join("docker/connect-local/Caddyfile")
                        .display()
                )),
                dct::Volumes::Simple(format!(
                    "{}:/etc/caddy/certs:ro",
                    certs_dir(instance).display()
                )),
            ],
            networks: net_aliases(&[("services", &[SERVICE])]),
            ..Default::default()
        }),
    );
    Ok(())
}

/// What a rendered compose (`docker compose config` as JSON) lacks for the
/// consumers to reach the local Connect and read their flags from the stub.
pub fn compose_failures(services: &serde_json::Map<String, serde_json::Value>) -> Vec<String> {
    let mut failures = Vec::new();
    if !services.contains_key(SERVICE) {
        failures.push(format!("{SERVICE} is absent although {SWITCH}=true"));
    }
    let flags_host = format!("http://{SERVICE}:{FLAGS_PORT}");
    for name in CONSUMERS {
        let Some(service) = services.get(name) else {
            failures.push(format!("{name} is absent although it calls Connect"));
            continue;
        };
        let environment = &service["environment"];
        if environment["POSTHOG_HOST"].as_str() != Some(flags_host.as_str()) {
            failures.push(format!("{name} does not read its flags from {flags_host}"));
        }
        let trusts_ca = environment["SSL_CERT_DIR"].as_str() == Some(CA_DIR_MOUNT)
            && service["volumes"].as_array().is_some_and(|volumes| {
                volumes.iter().any(|volume| {
                    volume["target"].as_str() == Some(&format!("{CA_DIR_MOUNT}/ca.pem"))
                })
            });
        if !trusts_ca {
            failures.push(format!("{name} does not trust the development CA"));
        }
    }
    failures
}

/// The customer the local Connect seeds for this stack: [`CUSTOMER_KEY`],
/// allowed to send the browser back to the origins of the stack's Connect
/// callback (`OVERRIDE_COGNITION_PUBLIC_URL`) and frontend.
pub fn customers(stack_env: &BTreeMap<String, String>) -> Result<String> {
    let mut origins: Vec<String> = Vec::new();
    for key in ["OVERRIDE_COGNITION_PUBLIC_URL", "FRONTEND_ORIGIN"] {
        let url = stack_env
            .get(key)
            .with_context(|| format!("the stack's env has no {key}"))?;
        let origin = origin(url).with_context(|| format!("{key} ({url}) is not a URL"))?;
        if !origins.contains(&origin) {
            origins.push(origin);
        }
    }
    Ok(serde_json::json!([{
        "name": CUSTOMER_NAME,
        "key": CUSTOMER_KEY,
        "origins": origins,
    }])
    .to_string())
}

/// The origin of an absolute http(s) URL, serialized as Connect compares
/// origins (`Url::origin`).
fn origin(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.origin().ascii_serialization())
}

/// `cargo x connect-for-stack`: run Connect and its mock vendors for a
/// running `CONNECT_LOCAL=true` stack, on the instance's Connect port, until
/// interrupted.
pub fn run_for_stack(instance: &Instance) -> Result<()> {
    let generated = instance.artifact_dir().join("local.generated.env");
    let stack_env = read_env(&generated).with_context(|| {
        format!(
            "reading {}: start the stack first (CONNECT_LOCAL=true just run_local{})",
            generated.display(),
            super::summary::instance_flags(instance)
        )
    })?;
    if !enabled(Mode::Local, &stack_env) {
        bail!(
            "this stack was not started with {SWITCH}=true, so it does not call a local Connect; \
             restart it with CONNECT_LOCAL=true just run_local{}",
            super::summary::instance_flags(instance)
        );
    }
    // `exec`: local.sh becomes this process, so a signal to either stops
    // Connect, its mocks and their Postgres through local.sh's own cleanup.
    let error = Command::new(super::repo_root().join("connect/tooling/local.sh"))
        .arg("up")
        .current_dir(super::repo_root())
        .env("CONNECT_PORT", instance.port(Port::Connect).to_string())
        .env("CONNECT_LOCAL_CUSTOMERS", customers(&stack_env)?)
        .exec();
    Err(error).context("running connect/tooling/local.sh (inside nix develop)")
}

/// Say so when a stack that ran with the switch on restarts without it: the
/// switch comes from each start's environment, and the consumers would
/// silently go back to the Connect the rest of the env names.
pub fn warn_if_turned_off(mode: Mode, previous: &Path, env: &BTreeMap<String, String>) {
    let was_on = read_env(previous).is_ok_and(|previous| enabled(mode, &previous));
    if was_on && !enabled(mode, env) {
        eprintln!(
            "note: this stack ran with {SWITCH}=true and now starts without it, so it no \
             longer calls the local Connect; set it on this start or in an --env-file"
        );
    }
}

/// A stack's generated env file.
fn read_env(path: &Path) -> Result<BTreeMap<String, String>> {
    let mut env = BTreeMap::new();
    for item in dotenvy::from_path_iter(path)? {
        let (key, value) = item?;
        env.insert(key, value);
    }
    Ok(env)
}

/// The summary line telling the developer how to start Connect.
pub fn start_command(instance: &Instance) -> String {
    format!(
        "just connect-for-stack{}",
        super::summary::instance_flags(instance)
    )
}

#[cfg(test)]
mod test;
