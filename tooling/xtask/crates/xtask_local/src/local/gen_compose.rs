//! Generates the per-instance docker-compose override.
//!
//! The override is built as a typed [`docker_compose_types::Compose`] model
//! (not hand-written YAML): each Rust service is converted to the prebuilt
//! runtime image with the host binary dir bind-mounted at `/app/out`, the
//! companion infra services (LocalStack, Mailpit, reverse proxy) are added, and
//! FusionAuth is repointed at the generated kickstart.
//!
//! The only thing the typed model can't express is Compose's `!reset` /
//! `!override` merge tags (needed to drop the inherited `build:` and to replace
//! inherited `ports:`/`volumes:` rather than append). Those are emitted via
//! `serde_yaml`'s native tagged-value support — still structured data, no string
//! munging.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result};
use docker_compose_types as dct;
use indexmap::IndexMap;
use serde_yaml::Value;
use serde_yaml::value::{Tag, TaggedValue};
use sha2::{Digest, Sha256};

use super::build::{BinariesDir, runtime_image_tag};
use super::computers::{Computers, Fleet};
use super::instance::{Instance, Port};
use super::internal_rpc::{RpcService, SLACK_IMPORT_WORKER_CONTAINER};
use super::inventory::{OPENBAO_IMAGE, RustService, services_for_mode};
use super::{
    Mode, agent_mailbox_fake_vendor, capsolver_emulator, google_emulator, microsoft_emulator,
    model_emulator, repo_root,
};

#[cfg(test)]
mod test;

/// The one Rust service with a second listener: the agent egress proxy inside
/// `agent_harness_service`, on the container port `EGRESS_PORT` defaults to.
const EGRESS_SERVICE: &str = "agent_harness_service";
const EGRESS_CONTAINER_PORT: u16 = 8102;

pub const LOCALSTACK_IMAGE: &str = "localstack/localstack:4";
pub const MAILPIT_IMAGE: &str = "axllent/mailpit:v1.20";
pub const CADDY_IMAGE: &str = "caddy:2-alpine";
const SDK_WEBHOOK_RELAY_IMAGE: &str = "macro-sdk-webhook-relay";

/// Base-compose services that bind fixed host ports but aren't in our inventory
/// (reached via the proxy / container network, not the host). For named
/// instances we drop their host-port bindings so concurrent stacks don't collide
/// on 8787/6969/8096/8100/8933.
const AUX_HOST_PORT_SERVICES: &[&str] = &[
    "sync_service",
    "websocket_service",
    "lexical_service",
    "static_file_cdn",
    "ai_editing_worker",
    "analytics_proxy",
];

/// Restart policy for the Rust services: they exit on a failed first
/// connect, which a busy host can cause for a few seconds after start.
const SERVICE_RESTART: &str = "on-failure:10";

/// The host directory bind-mounted into FusionAuth at
/// `/usr/local/fusionauth/kickstart`. The kickstart writer fills it.
pub fn kickstart_dir(instance: &Instance) -> PathBuf {
    instance.artifact_dir().join("kickstart")
}

/// The generated Caddyfile path for this instance's reverse proxy.
pub fn caddyfile_path(instance: &Instance) -> PathBuf {
    instance.artifact_dir().join("proxy/Caddyfile")
}

/// Checked-in development CA and localhost fixtures.
pub fn tls_certs_dir() -> PathBuf {
    repo_root().join("infra/local/certs")
}

/// The sidecars a stack's resolved env turns on. They are not Rust services
/// of ours, so they have no modes in the inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sidecars {
    /// Run real IMAP/submission and deterministic mail rollout flags for this local instance.
    pub imap_lab: bool,
    /// Forwards real Gmail watch notifications to the email service. On when
    /// the env carries the forwarder's service-account key.
    pub gmail_forwarder: bool,
    /// The Gmail emulator, in place of Google. On when the stack runs its own
    /// FusionAuth and the env names no real Google client.
    pub gmail_emulator: bool,
    /// The Outlook emulator, in place of Microsoft. On when the stack runs
    /// its own FusionAuth and the env names no real Microsoft client.
    pub outlook_emulator: bool,
    /// The model emulator, in place of Gemini. On when the stack is
    /// self-contained and the env names no real Gemini key.
    pub model_emulator: bool,
    /// The CapSolver emulator, in place of CapSolver. On when the stack is
    /// self-contained and the env names no real CapSolver key.
    pub capsolver_emulator: bool,
    /// The fake deadsimple.email API, in place of the provider. On when the
    /// stack is self-contained and the env names no real provider key.
    pub agent_mailbox_fake_vendor: bool,
    /// The connector service, built from the macro-inc/connect checkout the
    /// env names (`MACRO_LOCAL_CONNECTOR`).
    pub connector: bool,
}

impl Sidecars {
    pub fn from_env(mode: Mode, env: &std::collections::BTreeMap<String, String>) -> Self {
        Sidecars {
            imap_lab: mode == Mode::Local && env.get("IMAP_LAB").is_some_and(|v| v == "true"),
            gmail_forwarder: mode.spec().runs_local_infra
                && env
                    .get("GMAIL_FORWARDER_SA_KEY")
                    .is_some_and(|key| !key.trim().is_empty()),
            gmail_emulator: google_emulator::stands_in(mode, env),
            outlook_emulator: microsoft_emulator::stands_in(mode, env),
            model_emulator: model_emulator::stands_in(mode, env),
            capsolver_emulator: capsolver_emulator::stands_in(mode, env),
            agent_mailbox_fake_vendor: agent_mailbox_fake_vendor::stands_in(mode, env),
            connector: super::connector::checkout(mode, env).is_some(),
        }
    }
}

/// Build the override (typed model), apply the merge tags, and write it.
/// `static_frontend` mounts the staged app bundle into the proxy (headless
/// stacks serve the frontend from Caddy instead of a dev server).
pub fn generate(
    mode: Mode,
    instance: &Instance,
    binaries: &BinariesDir,
    static_frontend: bool,
    sidecars: Sidecars,
    computers: &Computers,
) -> Result<PathBuf> {
    super::tls::issue(instance)?;
    // Both Compose modes boot services with ENVIRONMENT=local and use
    // local RPC identities for calls within the stack.
    let internal_rpc = super::internal_rpc::issue(instance)?;
    let mut services: IndexMap<String, Option<dct::Service>> = IndexMap::new();
    let mounts = binaries.compose_mounts();
    let runtime_libraries = binaries.runtime_library_path();
    let runtime_image = runtime_image_tag(super::arch::detect()?)?;

    let imap_lab_ca = if sidecars.imap_lab {
        Some(
            std::fs::read_to_string(repo_root().join("docker/imap-lab/generated/ca.pem"))
                .context("prepare the local IMAP lab with bash docker/imap-lab/prepare.sh")?,
        )
    } else {
        None
    };

    // 1. Rust services → runtime image + mounted binaries.
    for svc in services_for_mode(mode) {
        let mut environment = vec![("PORT", "8080")];
        if let Some(libraries) = &runtime_libraries {
            environment.push(("LD_LIBRARY_PATH", libraries.as_str()));
        }
        if sidecars.imap_lab
            && matches!(
                svc.compose_name,
                "authentication-service"
                    | "email_service"
                    | "email_pubsub_workers"
                    | "document_storage_service"
                    | "agent_harness_service"
            )
        {
            environment.extend([
                ("POSTHOG_HOST", "http://imap-lab-flags:8080"),
                ("POSTHOG_API_KEY", "local-posthog-project-key"),
            ]);
            // The engine runs inside both email processes.
            if matches!(svc.compose_name, "email_service" | "email_pubsub_workers")
                && let Some(ca) = imap_lab_ca.as_deref()
            {
                environment.extend([
                    ("IMAP_TEST_TRUST_ROOT_PEM", ca),
                    ("IMAP_TEST_ENDPOINT_MAP", r#"{"maillab.example.net:993":"imap-lab-dovecot:31993","maillab.example.net:143":"imap-lab-dovecot:31143","maillab.example.net:465":"imap-lab-dovecot:31465","maillab.example.net:587":"imap-lab-dovecot:31587"}"#),
                ]);
            }
        } else if sidecars.outlook_emulator
            && svc.compose_name == microsoft_emulator::AUTHENTICATION_SERVICE
        {
            environment.extend(microsoft_emulator::authentication_service_env());
        }
        // Each service's own internal-RPC leaf: per container, so it wins
        // over the shared env file (Doppler and the boot stubs).
        if let Some(credentials) = RpcService::of_container(svc.compose_name)
            .and_then(|service| internal_rpc.get(&service))
        {
            environment.extend(credentials.env());
        }
        let pubsub_workers_env = microsoft_emulator::pubsub_workers_env(instance);
        if sidecars.outlook_emulator && svc.compose_name == microsoft_emulator::PUBSUB_WORKERS {
            environment.extend(
                pubsub_workers_env
                    .iter()
                    .map(|(name, value)| (*name, value.as_str())),
            );
        }
        let mut s = dct::Service {
            image: Some(runtime_image.clone()),
            volumes: mounts.iter().cloned().map(dct::Volumes::Simple).collect(),
            environment: kv(&environment),
            // On a busy Docker host a container's networks can take seconds
            // to pass traffic after it starts, so a service's first connect to
            // Postgres or Redis fails ("No route to host"); retry instead of
            // leaving the stack half up.
            restart: Some(SERVICE_RESTART.to_string()),
            ..Default::default()
        };
        let ports = published_ports(mode, instance, svc);
        if !ports.is_empty() {
            s.ports = dct::Ports::Short(ports);
        }
        services.insert(svc.compose_name.to_string(), Some(s));
    }
    // The opt-in worker keeps its static Compose build and profile.
    if mode == Mode::Local
        && let Some(credentials) = internal_rpc.get(&RpcService::SlackImportWorker)
    {
        services.insert(
            SLACK_IMPORT_WORKER_CONTAINER.to_owned(),
            Some(dct::Service {
                environment: kv(&credentials.env()),
                ..Default::default()
            }),
        );
    }
    add_computers(&mut services, computers)?;

    // The reverse proxy is the frontend's single origin in every mode, and
    // LocalStack runs in every mode (dev's `dev_personal` notification queue
    // lives there too).
    add_proxy_service(
        &mut services,
        instance,
        static_frontend,
        mode.spec().runs_local_infra,
    );
    add_localstack_service(&mut services, instance);
    // The rest of the local infra (FusionAuth, Mailpit, per-instance Postgres/
    // Redis/OpenSearch port remaps) only for the self-contained local stacks.
    if mode.spec().runs_local_infra {
        add_local_infra(&mut services, instance, static_frontend)?;
        add_sdk_webhook_relay(&mut services, instance)?;
    }
    if sidecars.imap_lab {
        add_imap_lab(&mut services);
    }
    // Live Gmail sync: forward watch notifications from the instance's own
    // Pub/Sub subscription to the email service's webhook. Per-instance
    // subscriptions (created by the forwarder on startup) let concurrent
    // stacks sync independently — a subscription is a queue, not a broadcast,
    // so sharing one would make instances steal each other's notifications.
    // Gated on the SA key being present in the resolved env.
    if sidecars.gmail_emulator {
        let mut volumes = mounts.clone();
        volumes.push(google_emulator::seed_volume());
        services.insert(
            google_emulator::SERVICE.to_string(),
            Some(dct::Service {
                image: Some(runtime_image.clone()),
                volumes: volumes.into_iter().map(dct::Volumes::Simple).collect(),
                command: Some(dct::Command::Args(google_emulator::command())),
                ports: dct::Ports::Short(vec![google_emulator::published_port(instance)]),
                // The services call it on their network; FusionAuth, which
                // exchanges sign-in codes with it, only joins `auth`.
                networks: net_aliases(&[
                    ("services", &[google_emulator::network_alias()]),
                    ("auth", &[google_emulator::network_alias()]),
                ]),
                ..Default::default()
            }),
        );
    }
    if sidecars.outlook_emulator {
        let mut volumes = mounts.clone();
        volumes.push(microsoft_emulator::seed_volume());
        volumes.push(microsoft_emulator::authority_volume());
        services.insert(
            microsoft_emulator::SERVICE.to_string(),
            Some(dct::Service {
                image: Some(runtime_image.clone()),
                volumes: volumes.into_iter().map(dct::Volumes::Simple).collect(),
                command: Some(dct::Command::Args(microsoft_emulator::command(instance))),
                ports: dct::Ports::Short(vec![microsoft_emulator::published_port(instance)]),
                // The services call it on their network; FusionAuth, which
                // discovers its endpoints and exchanges sign-in codes with
                // it, only joins `auth`.
                networks: net_aliases(&[
                    ("services", &[microsoft_emulator::network_alias()]),
                    ("auth", &[microsoft_emulator::network_alias()]),
                ]),
                ..Default::default()
            }),
        );
    }
    if sidecars.connector {
        for (name, service) in
            super::connector::services(instance, |alias| net_aliases(&[("services", &[alias])]))?
        {
            services.insert(name, Some(service));
        }
    }
    if sidecars.model_emulator {
        services.insert(
            model_emulator::SERVICE.to_string(),
            Some(dct::Service {
                image: Some(runtime_image.clone()),
                volumes: mounts.iter().cloned().map(dct::Volumes::Simple).collect(),
                command: Some(dct::Command::Args(model_emulator::command())),
                ports: dct::Ports::Short(vec![model_emulator::published_port(instance)]),
                networks: net_aliases(&[("services", &[model_emulator::network_alias()])]),
                ..Default::default()
            }),
        );
    }
    if sidecars.capsolver_emulator {
        services.insert(
            capsolver_emulator::SERVICE.to_string(),
            Some(dct::Service {
                image: Some(runtime_image.clone()),
                volumes: mounts.iter().cloned().map(dct::Volumes::Simple).collect(),
                command: Some(dct::Command::Args(capsolver_emulator::command())),
                ports: dct::Ports::Short(vec![capsolver_emulator::published_port(instance)]),
                networks: net_aliases(&[("services", &[capsolver_emulator::network_alias()])]),
                ..Default::default()
            }),
        );
    }
    if sidecars.agent_mailbox_fake_vendor {
        services.insert(
            agent_mailbox_fake_vendor::SERVICE.to_string(),
            Some(dct::Service {
                image: Some(runtime_image.clone()),
                volumes: mounts.iter().cloned().map(dct::Volumes::Simple).collect(),
                command: Some(dct::Command::Args(agent_mailbox_fake_vendor::command())),
                ports: dct::Ports::Short(vec![agent_mailbox_fake_vendor::published_port(instance)]),
                networks: net_aliases(&[(
                    "services",
                    &[agent_mailbox_fake_vendor::network_alias()],
                )]),
                ..Default::default()
            }),
        );
    }
    if sidecars.gmail_forwarder {
        services.insert(
            "gmail_forwarder".to_string(),
            Some(dct::Service {
                image: Some(runtime_image.clone()),
                volumes: mounts.iter().cloned().map(dct::Volumes::Simple).collect(),
                command: Some(dct::Command::Args(
                    [
                        "/app/out/seed_cli",
                        "--yes",
                        "gmail",
                        "forward",
                        "--target",
                        "http://email-service:8080/gmail/webhook",
                        "--subscription",
                        &format!(
                            "projects/macro-email-testing/subscriptions/gmail-local-watch-{}",
                            instance.name()
                        ),
                    ]
                    .iter()
                    .map(|s| s.to_string())
                    .collect(),
                )),
                env_file: Some(dct::StringOrList::Simple("${MACRO_ENV_FILE}".to_string())),
                networks: net_aliases(&[("services", &["gmail-forwarder"])]),
                ..Default::default()
            }),
        );
    }

    let compose = dct::Compose {
        services: dct::Services(services),
        ..Default::default()
    };

    // Serialize the typed model, then layer in the merge tags + (named instance)
    // external network/volume definitions, which the schema can't represent.
    let mut value = serde_yaml::to_value(&compose).context("serializing compose override")?;
    apply_tags(&mut value, mode, instance);
    set_networks_and_volumes(&mut value, mode, instance);
    if !instance.is_default() {
        set_external_project_networks(&mut value, instance);
    }

    let yaml = serde_yaml::to_string(&value).context("rendering override yaml")?;
    let artifact_dir = instance.ensure_artifact_dir()?;
    let path = artifact_dir.join("docker-compose.override.yml");
    // The override contains local RPC private keys. Replace it atomically
    // with a file that is private from creation, even on subsequent writes.
    let mut file = tempfile::NamedTempFile::new_in(&artifact_dir)
        .context("creating private Compose override")?;
    write!(
        file,
        "# GENERATED by `cargo x` (local::gen_compose) — do not edit.\nname: {}\n{yaml}",
        instance.project_name()
    )
    .with_context(|| format!("writing {}", path.display()))?;
    file.persist(&path)
        .with_context(|| format!("replacing {}", path.display()))?;
    Ok(path)
}

fn published_ports(mode: Mode, instance: &Instance, service: &RustService) -> Vec<String> {
    let mut ports = Vec::new();
    if !mode.spec().runs_local_infra {
        return ports;
    }
    // Named instances replace inherited bindings. The harness has no base
    // binding, so the default instance must publish its API port too.
    if (!instance.is_default() || service.compose_name == EGRESS_SERVICE)
        && let Some(port) = service.host_port
    {
        ports.push(format!("{}:8080", instance.port(port)));
    }
    if service.compose_name == EGRESS_SERVICE {
        ports.push(format!(
            "{}:{EGRESS_CONTAINER_PORT}",
            instance.port(Port::AgentHarnessEgress)
        ));
        ports.push(format!("{}:2222", instance.port(Port::PreviewSsh)));
    }
    ports
}

/// Wire the harness's computer control plane to its fleet (see
/// [`computers`]).
fn add_computers(
    services: &mut IndexMap<String, Option<dct::Service>>,
    computers: &Computers,
) -> Result<()> {
    match computers.fleet() {
        Fleet::Off => {
            let harness = services
                .get_mut(EGRESS_SERVICE)
                .and_then(Option::as_mut)
                .context("the computer control plane runs in agent_harness_service")?;
            let dct::Environment::KvPair(env) = &mut harness.environment else {
                anyhow::bail!("harness environment must be a key-value map");
            };
            // The harness reads an absent `COMPUTERS_FLEET` as "no fleet" and
            // rejects any other value, so drop every computer setting.
            env.retain(|key, _| !key.starts_with("COMPUTERS_"));
        }
        Fleet::Docker => {
            // Same path on both sides: the harness writes enrollments here and
            // hands the daemon bind sources below it.
            let dir = computers.enrollment_dir();
            std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
            let harness = services
                .get_mut(EGRESS_SERVICE)
                .and_then(Option::as_mut)
                .context("the computer control plane runs in agent_harness_service")?;
            harness
                .volumes
                .push(dct::Volumes::Simple(format!("{0}:{0}", dir.display())));
        }
    }
    Ok(())
}

fn add_sdk_webhook_relay(
    services: &mut IndexMap<String, Option<dct::Service>>,
    instance: &Instance,
) -> Result<()> {
    super::sdk_webhook::ensure_keys(instance)?;
    let context = repo_root().join("infra/local/sdk-webhook-relay");
    let dockerfile = std::fs::read(context.join("Dockerfile"))
        .with_context(|| format!("reading {}/Dockerfile", context.display()))?;
    let build = dct::BuildStep::Advanced(dct::AdvancedBuildStep {
        context: context.display().to_string(),
        ..Default::default()
    });
    services.insert(
        "sdk-webhook-relay".to_string(),
        Some(dct::Service {
            image: Some(sdk_webhook_relay_image(&dockerfile)),
            build_: Some(build),
            ports: dct::Ports::Short(vec![format!(
                "127.0.0.1:{}:22",
                super::sdk_webhook::ssh_port(instance)
            )]),
            volumes: vec![dct::Volumes::Simple(format!(
                "{}:/etc/ssh/authorized_keys/{}:ro",
                super::sdk_webhook::key_dir(instance)
                    .join("id_ed25519.pub")
                    .display(),
                "sdk-webhook"
            ))],
            networks: net_aliases(&[("services", &["sdk-webhook-relay"])]),
            ..Default::default()
        }),
    );
    Ok(())
}

/// The relay's image tag, keyed on its Dockerfile. Compose only builds a tag that
/// is missing, so a fixed tag keeps serving an image older than the Dockerfile.
fn sdk_webhook_relay_image(dockerfile: &[u8]) -> String {
    let digest = format!("{:x}", Sha256::digest(dockerfile));
    format!("{SDK_WEBHOOK_RELAY_IMAGE}:{}", &digest[..12])
}

/// LocalStack (S3/SQS/DynamoDB), reachable as `localstack` on both networks.
/// Used by local AND dev — dev's `dev_personal` notification queue lives here.
fn add_localstack_service(
    services: &mut IndexMap<String, Option<dct::Service>>,
    instance: &Instance,
) {
    services.insert(
        "localstack".to_string(),
        Some(dct::Service {
            image: Some(LOCALSTACK_IMAGE.to_string()),
            // `kms` for the Cursor API key CMK (see `localstack::create_kms_keys`).
            // LocalStack only starts the services named here, so an omission
            // shows up as `"kms": "disabled"` on its health endpoint rather
            // than as a connection error.
            environment: kv(&[("SERVICES", "sqs,dynamodb,s3,kms")]),
            // Probe the readiness endpoint over loopback instead of the
            // image's own healthcheck, which shells out to `localstack status
            // services`. That CLI resolves `localhost.localstack.cloud`, a
            // public name; where DNS cannot reach it the probe takes ~40s
            // against its 10s timeout, so the container never reports healthy
            // and `compose up --wait` fails the whole stack even though
            // LocalStack is serving fine. Overriding only the probe keeps
            // `LOCALSTACK_HOST` unset, so the hostname LocalStack advertises
            // in returned SQS/S3 URLs stays `localstack`, which is how every
            // other container addresses it.
            healthcheck: Some(dct::Healthcheck {
                test: Some(dct::HealthcheckTest::Multiple(vec![
                    "CMD-SHELL".to_string(),
                    "curl -fsS http://localhost:4566/_localstack/health".to_string(),
                ])),
                interval: Some("10s".to_string()),
                timeout: Some("10s".to_string()),
                retries: 5,
                start_period: Some("180s".to_string()),
                start_interval: Some("1s".to_string()),
                ..Default::default()
            }),
            ports: dct::Ports::Short(vec![format!("{}:4566", instance.port(Port::LocalStack))]),
            networks: net_aliases(&[
                ("databases", &["localstack"]),
                ("services", &["localstack"]),
            ]),
            ..Default::default()
        }),
    );
}

/// The single-origin reverse proxy (Caddy). Added in every mode — it's how the
/// frontend reaches the local service containers. Headless stacks also mount
/// the staged app bundle so Caddy serves the frontend itself (see
/// `proxy::FRONTEND_STATIC`).
fn add_proxy_service(
    services: &mut IndexMap<String, Option<dct::Service>>,
    instance: &Instance,
    static_frontend: bool,
    previews: bool,
) {
    let proxy_port = instance.port(Port::Proxy);
    let mut volumes = vec![
        dct::Volumes::Simple(format!(
            "{}:/etc/caddy/Caddyfile:ro",
            caddyfile_path(instance).display()
        )),
        dct::Volumes::Simple(format!(
            "{}:/etc/caddy/certs:ro",
            super::tls::certs_dir(instance).display()
        )),
    ];
    if static_frontend {
        volumes.push(dct::Volumes::Simple(format!(
            "{}:/srv/frontend:ro",
            super::frontend::static_dir(instance).display()
        )));
    }
    let mut ports = vec![format!("{proxy_port}:{proxy_port}")];
    // Docker computers reach the gateway by the proxy's services-network name.
    let computer_gateway_port = instance.port(Port::ComputerGateway);
    if previews {
        ports.push(format!("{}:8443", instance.port(Port::PreviewHttps)));
        volumes.push(dct::Volumes::Simple(format!(
            "{}:/data",
            instance.artifact_dir().join("preview-caddy-data").display()
        )));
    }
    services.insert(
        "proxy".to_string(),
        Some(dct::Service {
            image: Some(CADDY_IMAGE.to_string()),
            environment: kv(&[
                ("PROXY_PORT", &proxy_port.to_string()),
                ("COMPUTER_GATEWAY_PORT", &computer_gateway_port.to_string()),
                ("VITE_PORT", &instance.port(Port::Frontend).to_string()),
            ]),
            extra_hosts: vec!["host.docker.internal:host-gateway".to_string()],
            ports: dct::Ports::Short(ports),
            volumes,
            networks: dct::Networks::Simple(vec!["services".to_string(), "databases".to_string()]),
            ..Default::default()
        }),
    );
}

/// Add the local-only companion infra services (FusionAuth override + Mailpit)
/// and, for named instances, the remapped infra ports. LocalStack is added
/// separately (it runs in every mode), so it is not included here.
fn add_local_infra(
    services: &mut IndexMap<String, Option<dct::Service>>,
    instance: &Instance,
    static_frontend: bool,
) -> Result<()> {
    services.insert(
        "openbao".to_string(),
        Some(dct::Service {
            image: Some(OPENBAO_IMAGE.to_string()),
            entrypoint: Some(dct::Entrypoint::List(vec![
                "/usr/bin/dumb-init".to_string(),
                "--".to_string(),
                "/bin/sh".to_string(),
                "/openbao/config/start.sh".to_string(),
            ])),
            command: Some(dct::Command::Args(vec![])),
            volumes: vec![
                dct::Volumes::Simple(format!(
                    "{}:/openbao/config/macro-local.hcl:ro,z",
                    repo_root().join("infra/local/openbao/local.hcl").display()
                )),
                dct::Volumes::Simple(format!(
                    "{}:/openbao/config/start.sh:ro,z",
                    repo_root().join("infra/local/openbao/start.sh").display()
                )),
                dct::Volumes::Simple("openbao_data:/openbao/file".to_string()),
            ],
            environment: kv(&[("BAO_ADDR", "http://127.0.0.1:8200")]),
            restart: Some("unless-stopped".to_string()),
            ports: dct::Ports::Short(vec![format!(
                "127.0.0.1:{}:8200",
                instance.port(Port::OpenBao)
            )]),
            healthcheck: Some(dct::Healthcheck {
                test: Some(dct::HealthcheckTest::Multiple(vec![
                    "CMD".to_string(),
                    "bao".to_string(),
                    "status".to_string(),
                ])),
                interval: Some("5s".to_string()),
                timeout: Some("3s".to_string()),
                retries: 10,
                ..Default::default()
            }),
            networks: net_aliases(&[("services", &["openbao"])]),
            ..Default::default()
        }),
    );

    // This per-instance directory belongs only to FusionAuth. Private SELinux
    // relabeling keeps the kickstart readable without sharing its container label.
    let mut fusionauth = dct::Service {
        environment: kv(&[(
            "FUSIONAUTH_APP_KICKSTART_FILE",
            "/usr/local/fusionauth/kickstart/kickstart.json",
        )]),
        volumes: vec![
            dct::Volumes::Simple("fusionauth_config:/usr/local/fusionauth/config".to_string()),
            dct::Volumes::Simple(format!(
                "{}:/usr/local/fusionauth/kickstart:ro,Z",
                kickstart_dir(instance).display()
            )),
        ],
        ..Default::default()
    };
    if !instance.is_default() {
        fusionauth.ports =
            dct::Ports::Short(vec![format!("{}:9011", instance.port(Port::FusionAuth))]);
    }
    services.insert("fusionauth".to_string(), Some(fusionauth));

    // Mailpit is also on `auth` so FusionAuth can deliver passwordless codes.
    // Only headless mode moves its UI under the proxy-friendly /mailpit root;
    // attached run_local preserves the existing direct UI at port 8025.
    let mut mailpit_env = vec![
        ("MP_SMTP_AUTH_ACCEPT_ANY", "1"),
        ("MP_SMTP_AUTH_ALLOW_INSECURE", "1"),
    ];
    if static_frontend {
        mailpit_env.push(("MP_WEBROOT", "/mailpit"));
    }
    services.insert(
        "mailpit".to_string(),
        Some(dct::Service {
            image: Some(MAILPIT_IMAGE.to_string()),
            environment: kv(&mailpit_env),
            ports: dct::Ports::Short(vec![
                format!("{}:1025", instance.port(Port::MailpitSmtp)),
                format!("{}:8025", instance.port(Port::MailpitUi)),
            ]),
            networks: net_aliases(&[("services", &["mailpit"]), ("auth", &["mailpit"])]),
            ..Default::default()
        }),
    );

    // Named instances also remap the included infra services' host ports.
    if !instance.is_default() {
        services.insert(
            "postgres".to_string(),
            Some(ports_only(vec![format!(
                "{}:5432",
                instance.port(Port::Postgres)
            )])),
        );
        services.insert(
            "redis".to_string(),
            Some(ports_only(vec![
                format!("{}:6379", instance.port(Port::Redis)),
                format!("{}:8001", instance.port(Port::RedisUi)),
            ])),
        );
        services.insert(
            "search".to_string(),
            Some(ports_only(vec![
                format!("{}:9200", instance.port(Port::OpenSearch)),
                format!("{}:9600", instance.port(Port::OpenSearchPa)),
            ])),
        );
        // Kafka also needs its host-facing ADVERTISED listener to carry the
        // remapped port — clients redial the advertised address, not the
        // bootstrap one, so the base compose's `localhost:9092` would send a
        // named instance's clients to the default instance's broker.
        let kafka_port = instance.port(Port::Kafka);
        services.insert(
            "kafka".to_string(),
            Some(dct::Service {
                ports: dct::Ports::Short(vec![format!("{kafka_port}:9092")]),
                environment: kv(&[(
                    "KAFKA_ADVERTISED_LISTENERS",
                    &format!("PLAINTEXT://kafka:29092,PLAINTEXT_HOST://localhost:{kafka_port}"),
                )]),
                ..Default::default()
            }),
        );
        // The auxiliary services' host-port bindings are dropped in `apply_tags`
        // (an empty `ports:` can't be expressed in the typed model — it needs the
        // `!override []` merge tag).
    }

    // Every instance, the default one included, runs the content-tagged images.
    for image in content_tagged_images() {
        let tag = image.tag()?;
        if let Some(service) = services
            .entry(image.service.to_string())
            .or_insert_with(|| Some(dct::Service::default()))
        {
            service.image = Some(tag);
        }
    }
    Ok(())
}

/// Emit the Compose merge tags the typed schema can't represent:
/// - every Rust service drops the inherited `build:` (`!reset null`);
/// - in dev, services also drop `depends_on` (we start only the binaries);
/// - named-instance `ports:` and FusionAuth `volumes:` replace rather than
///   append (`!override`).
fn apply_tags(value: &mut Value, mode: Mode, instance: &Instance) {
    let Some(services) = value.get_mut("services").and_then(Value::as_mapping_mut) else {
        return;
    };
    let runs_local_infra = mode.spec().runs_local_infra;
    for svc in services_for_mode(mode) {
        let Some(s) = services
            .get_mut(svc.compose_name)
            .and_then(Value::as_mapping_mut)
        else {
            continue;
        };
        s.insert("build".into(), reset_null());
        if !runs_local_infra {
            // Dev starts only the binaries — drop the base `depends_on` so it
            // doesn't pull up the deployed-equivalent infra containers.
            s.insert("depends_on".into(), reset_null());
        } else if !instance.is_default() {
            override_in_place(s, "ports");
        }
    }
    if runs_local_infra {
        if let Some(fa) = services
            .get_mut("fusionauth")
            .and_then(Value::as_mapping_mut)
        {
            override_in_place(fa, "volumes");
            if !instance.is_default() {
                override_in_place(fa, "ports");
            }
        }
        if !instance.is_default() {
            // Remapped infra ports REPLACE the inherited `ports:`.
            for infra in ["postgres", "redis", "search", "kafka"] {
                if let Some(s) = services.get_mut(infra).and_then(Value::as_mapping_mut) {
                    override_in_place(s, "ports");
                }
            }
            // Drop the aux services' fixed host ports (reached via the proxy /
            // container network) so concurrent named stacks don't collide. An
            // empty `ports:` can't be built in the typed model, so inject the
            // `!override []` directly: `{ports: !override []}` merges over the
            // base service, replacing its host-port list with nothing.
            for name in AUX_HOST_PORT_SERVICES {
                let entry = services
                    .entry(Value::from(*name))
                    .or_insert_with(|| Value::Mapping(serde_yaml::Mapping::new()));
                if let Some(m) = entry.as_mapping_mut() {
                    m.insert("ports".into(), override_tag(Value::Sequence(vec![])));
                }
            }
        }
    }
    // Generated companions do not inherit the base compose's common settings.
    // Apply after adding aux overrides so every generated service is covered.
    for service in services.values_mut().filter_map(Value::as_mapping_mut) {
        service.insert(
            "logging".into(),
            serde_yaml::to_value(serde_json::json!({
                "driver": "json-file",
                "options": { "max-size": "20m", "max-file": "3" }
            }))
            .expect("logging configuration is serializable"),
        );
    }
}

/// Define local storage and isolate named instances' networks and volumes.
fn set_networks_and_volumes(value: &mut Value, mode: Mode, instance: &Instance) {
    if !mode.spec().runs_local_infra {
        return;
    }

    if !instance.is_default() {
        set_external_networks_and_volumes(value, instance);
    }

    let map = value.as_mapping_mut().expect("compose root is a mapping");
    let volumes = map
        .entry(Value::from("volumes"))
        .or_insert_with(|| Value::Mapping(serde_yaml::Mapping::new()))
        .as_mapping_mut()
        .expect("compose volumes is a mapping");
    volumes.insert(
        "openbao_data".into(),
        serde_yaml::to_value(serde_json::json!({
            "name": format!("{}_openbao_data", instance.project_name())
        }))
        .expect("volume configuration is serializable"),
    );
}

/// Define the per-instance external networks and volumes (named-instance only).
fn set_external_networks_and_volumes(value: &mut Value, instance: &Instance) {
    let ext = |name: String| {
        let mut m = serde_yaml::Mapping::new();
        m.insert("external".into(), true.into());
        m.insert("name".into(), name.into());
        Value::Mapping(m)
    };
    let map = value.as_mapping_mut().expect("compose root is a mapping");
    map.insert(
        "networks".into(),
        Value::Mapping(
            [
                ("databases", instance.network_databases()),
                ("auth", instance.network_auth()),
            ]
            .into_iter()
            .map(|(k, n)| (Value::from(k), ext(n)))
            .collect(),
        ),
    );
    map.insert(
        "volumes".into(),
        Value::Mapping(
            [
                ("db", instance.volume_postgres()),
                ("cache", instance.volume_redis()),
                ("opensearch_data", instance.volume_opensearch()),
                ("kafka_data", instance.volume_kafka()),
                ("db_data", instance.volume_fusionauth_db()),
                ("fusionauth_config", instance.volume_fusionauth_config()),
            ]
            .into_iter()
            .map(|(k, n)| (Value::from(k), ext(n)))
            .collect(),
        ),
    );
}

/// Make the networks the base compose files define for each project external, so
/// they sit on the instance's allocated subnet instead of drawing from Docker's
/// small default pool. External also means an existing instance keeps the
/// networks it has: Compose never compares or recreates them.
fn set_external_project_networks(value: &mut Value, instance: &Instance) {
    let root = value.as_mapping_mut().expect("compose root is a mapping");
    let networks = root
        .entry("networks".into())
        .or_insert_with(|| Value::Mapping(serde_yaml::Mapping::new()))
        .as_mapping_mut()
        .expect("compose networks is a mapping");
    for (key, name) in [
        ("services", instance.network_services()),
        ("auth-internal", instance.network_auth_internal()),
    ] {
        let mut network = serde_yaml::Mapping::new();
        // The base files' `driver: bridge` conflicts with `external`.
        network.insert("driver".into(), reset_null());
        network.insert("external".into(), true.into());
        network.insert("name".into(), name.into());
        networks.insert(key.into(), Value::Mapping(network));
    }
}

/// `!reset null`.
fn reset_null() -> Value {
    Value::Tagged(Box::new(TaggedValue {
        tag: Tag::new("!reset"),
        value: Value::Null,
    }))
}

/// Wrap a value in the `!override` merge tag (replace-not-merge).
fn override_tag(value: Value) -> Value {
    Value::Tagged(Box::new(TaggedValue {
        tag: Tag::new("!override"),
        value,
    }))
}

/// Wrap an existing field value in the `!override` tag (replace-not-merge).
fn override_in_place(service: &mut serde_yaml::Mapping, field: &str) {
    if let Some(existing) = service.remove(field) {
        service.insert(field.into(), override_tag(existing));
    }
}

/// Test-only listeners on the instance's networks. The browser uses the real
/// public email API, and Dovecot delivers submission to the instance's Mailpit.
fn add_imap_lab(services: &mut IndexMap<String, Option<dct::Service>>) {
    let dir = repo_root().join("docker/imap-lab");
    // Dovecot owns submission authentication. The app's normal Mailpit advertises
    // AUTH for FusionAuth and rejects Dovecot's RFC 4954 MAIL FROM AUTH parameter.
    services.insert(
        "imap-lab-mailpit".into(),
        Some(dct::Service {
            image: Some(MAILPIT_IMAGE.into()),
            ports: dct::Ports::Short(vec!["127.0.0.1::8025".to_owned()]),
            networks: net_aliases(&[("services", &["imap-lab-mailpit"])]),
            ..Default::default()
        }),
    );
    services.insert(
        "imap-lab-dovecot".into(),
        Some(dct::Service {
            image: Some("dovecot/dovecot:2.4.4".into()),
            ports: dct::Ports::Short(vec!["127.0.0.1::31993".to_owned()]),
            environment: kv(&[("USER_PASSWORD", "pass")]),
            volumes: vec![
                dct::Volumes::Simple(format!(
                    "{}:/etc/dovecot/conf.d/zz-macro-lab.conf:ro",
                    dir.join("dovecot.conf").display()
                )),
                dct::Volumes::Simple(format!(
                    "{}:/etc/dovecot/conf.d/zzz-macro-browser-relay.conf:ro",
                    dir.join("browser-relay.conf").display()
                )),
                dct::Volumes::Simple(format!(
                    "{}:/etc/dovecot/lab-tls/server.pem:ro",
                    dir.join("generated/server.pem").display()
                )),
                dct::Volumes::Simple(format!(
                    "{}:/etc/dovecot/lab-tls/server.key:ro",
                    dir.join("generated/server.key").display()
                )),
            ],
            networks: net_aliases(&[("services", &["imap-lab-dovecot"])]),
            ..Default::default()
        }),
    );
    services.insert(
        "imap-lab-flags".into(),
        Some(dct::Service {
            image: Some(CADDY_IMAGE.into()),
            volumes: vec![dct::Volumes::Simple(format!(
                "{}:/etc/caddy/Caddyfile:ro",
                dir.join("flags.Caddyfile").display()
            ))],
            networks: net_aliases(&[
                ("services", &["imap-lab-flags"]),
                ("auth", &["imap-lab-flags"]),
            ]),
            ..Default::default()
        }),
    );
}

fn kv(pairs: &[(&str, &str)]) -> dct::Environment {
    dct::Environment::KvPair(
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), Some(dct::SingleValue::String(v.to_string()))))
            .collect(),
    )
}

fn net_aliases(pairs: &[(&str, &[&str])]) -> dct::Networks {
    dct::Networks::Advanced(dct::AdvancedNetworks(
        pairs
            .iter()
            .map(|(net, aliases)| {
                (
                    net.to_string(),
                    dct::MapOrEmpty::Map(dct::AdvancedNetworkSettings {
                        aliases: aliases.iter().map(|a| a.to_string()).collect(),
                        ..Default::default()
                    }),
                )
            })
            .collect(),
    ))
}

/// A repository-built image tagged by the content of everything its build
/// reads. Compose builds an image only when its tag is missing, so the tag
/// changes exactly when the image would: under a fixed tag a changed input
/// never reaches a machine that built the old one, and under compose's
/// per-project default name every new instance rebuilds. Images that copy the
/// whole repository (`COPY . .`) would otherwise rebuild after any edit at all,
/// about a minute each.
pub struct ContentTaggedImage {
    /// The compose service that runs it.
    pub service: &'static str,
    pub repository: &'static str,
    /// Repository paths whose content defines the image.
    inputs: fn() -> Result<Vec<String>>,
}

impl ContentTaggedImage {
    pub fn tag(&self) -> Result<String> {
        let inputs = (self.inputs)()?;
        let inputs: Vec<&str> = inputs.iter().map(String::as_str).collect();
        let key = super::content_key::of_paths(&super::repo_root(), &inputs)?;
        Ok(format!("{}:{}", self.repository, &key[..12]))
    }
}

pub fn content_tagged_images() -> [ContentTaggedImage; 3] {
    [
        ContentTaggedImage {
            service: "search",
            repository: "macro-local-opensearch",
            inputs: || Ok(vec!["infra/local/opensearch".to_string()]),
        },
        ContentTaggedImage {
            service: "sync_service",
            repository: "macro-local-sync-service",
            inputs: sync_service_inputs,
        },
        ContentTaggedImage {
            service: "lexical_service",
            repository: "macro-local-lexical-service",
            inputs: lexical_service_inputs,
        },
    ]
}

/// The sync worker is a Rust crate built to wasm: its workspace dependency
/// closure (the generated `.github/workspace-dep-closures.json`, which CI keeps
/// current) plus what every cargo build reads.
fn sync_service_inputs() -> Result<Vec<String>> {
    let closures = super::repo_root().join(".github/workspace-dep-closures.json");
    let raw =
        std::fs::read(&closures).with_context(|| format!("reading {}", closures.display()))?;
    let parsed: serde_json::Value =
        serde_json::from_slice(&raw).with_context(|| format!("parsing {}", closures.display()))?;
    let closure = parsed["closures"]["sync_service"]
        .as_array()
        .context("no sync_service closure in .github/workspace-dep-closures.json")?;
    let mut inputs: Vec<String> = [
        "docker/sync-service.Dockerfile",
        ".dockerignore",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        ".cargo",
        "vendor",
        "services/sync_service",
    ]
    .iter()
    .map(|path| path.to_string())
    .collect();
    for dir in closure {
        inputs.push(
            dir.as_str()
                .context("closure entries are paths")?
                .to_string(),
        );
    }
    Ok(inputs)
}

/// The lexical service installs the root JavaScript workspace and bundles its
/// server, which imports `packages/lexical-core`: the workspace's manifests,
/// lockfile and patches, the shared packages, and the service itself.
fn lexical_service_inputs() -> Result<Vec<String>> {
    let mut inputs: Vec<String> = [
        "docker/lexical-service.Dockerfile",
        "docker/lexical-service.Dockerfile.dockerignore",
        "package.json",
        "bun.lock",
        "bunfig.toml",
        "apps/web/patches",
        "packages",
        "vendor/ironcalc/pkg",
        "services/lexical_service",
    ]
    .iter()
    .map(|path| path.to_string())
    .collect();
    let manifest = super::repo_root().join("package.json");
    let raw =
        std::fs::read(&manifest).with_context(|| format!("reading {}", manifest.display()))?;
    let parsed: serde_json::Value =
        serde_json::from_slice(&raw).with_context(|| format!("parsing {}", manifest.display()))?;
    let members = parsed["workspaces"]["packages"]
        .as_array()
        .context("no workspaces.packages in package.json")?;
    for member in members {
        let member = member.as_str().context("workspace members are paths")?;
        inputs.push(format!("{member}/package.json"));
    }
    Ok(inputs)
}

/// Remove tags of the content-tagged images that are over three days old and
/// aren't the current one. Docker refuses to remove an image a container
/// (running or stopped) still uses, so a stopped instance keeps what it needs.
/// Best effort.
pub fn prune_content_tagged_images() {
    for image in content_tagged_images() {
        let Ok(current) = image.tag() else {
            continue;
        };
        let Ok(listed) = Command::new("docker")
            .args(["image", "ls", "--format", "{{.Repository}}:{{.Tag}}"])
            .arg("--filter")
            .arg(format!("reference={}", image.repository))
            .args(["--filter", "until=72h"])
            .output()
        else {
            continue;
        };
        for old in String::from_utf8_lossy(&listed.stdout).lines() {
            if old != current {
                let _ = Command::new("docker").args(["image", "rm", old]).output();
            }
        }
    }
}

fn ports_only(ports: Vec<String>) -> dct::Service {
    dct::Service {
        ports: dct::Ports::Short(ports),
        ..Default::default()
    }
}

/// The ordered compose file list run-local/run-dev/validate all use: the base
/// compose then the per-instance generated override.
pub fn compose_files(instance: &Instance) -> Vec<PathBuf> {
    vec![
        repo_root().join("docker/docker-compose.yml"),
        instance.artifact_dir().join("docker-compose.override.yml"),
    ]
}

/// A `docker compose` command wired for this instance.
pub fn docker_compose(
    instance: &Instance,
    files: &[PathBuf],
    generated_env: &std::path::Path,
) -> Command {
    let mut cmd = Command::new("docker");
    cmd.arg("compose")
        .arg("--project-directory")
        .arg(repo_root())
        .args(["-p", instance.project_name()]);
    for f in files {
        cmd.arg("-f").arg(f);
    }
    cmd.arg("--env-file").arg(generated_env);
    cmd.env("COMPOSE_PROJECT_NAME", instance.project_name());
    cmd.env("MACRO_ENV_FILE", generated_env);
    // Compose gives the shell precedence over --env-file. This key is owned
    // by the resolved run policy, so inherit it only from that generated file.
    cmd.env_remove("SYNC_SERVICE_OTEL_EXPORTER_OTLP_ENDPOINT");
    cmd
}
