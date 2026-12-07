//! The connector service (`services/connector_service`) in a local stack.
//!
//! It runs like every other Rust service (runtime image, binary mounted at
//! `/app/out`) with the stack's own infrastructure: a `connector` database on
//! the stack's Postgres (created here, migrated by the service at boot) and
//! the vault key [`resources::CONNECTOR_KMS_ALIAS`] in the stack's LocalStack,
//! made from the same id and material at every bring-up ([`kms_key`]).
//! Its settings are the ones its own local run uses
//! (`services/connector_service/local/run.sh`, README): the same secrets file
//! rules, the same token issuer and audience, the same callback-forward
//! overrides.
//!
//! The browser reaches its public pages through the proxy, on the stack's one
//! origin: `/connect/*`, `/v1/oauth/*` and `/installed` at the root
//! ([`PUBLIC_ROUTES`]). The service links its hosted page as
//! `<ConnectorHostedUrl>/connect/{session}` and overwrites any path, so the
//! routes can't sit under a prefix; nothing else in the stack (web app or
//! proxy route) uses them.
//!
//! Macro's services sign connector tokens with a P-256 key made once per
//! instance in its artifact dir; the connector verifies with its public half.
//! The connector signs its events with [`EVENTS_SIGNING_SECRET`]
//! (`CONNECTOR_EVENTS_SIGNING_SECRET`), which cognition is given too to
//! verify them: a fixed local value, the same one the connector's own
//! `local/run.sh` uses.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use docker_compose_types as dct;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::instance::{Instance, Port};
use super::stage::Stage;
use super::{repo_root, resources};

#[cfg(test)]
mod test;

/// The compose service (and cargo binary).
pub const SERVICE: &str = "connector_service";
/// The in-network name Macro's services call it by.
pub const NETWORK_ALIAS: &str = "connector";
/// The private API's container port (`PORT`).
pub const PRIVATE_PORT: u16 = 8080;
/// The public pages' container port (`PUBLIC_PORT`).
pub const PUBLIC_PORT: u16 = 18080;
/// The connector's own database on the stack's Postgres.
pub const DATABASE: &str = "connector";
/// What the proxy sends to the public port, at the root of the stack's origin.
pub const PUBLIC_ROUTES: &[&str] = &["/connect", "/v1/oauth", "/installed"];
/// Its public listener whole, under a prefix: `<origin>/connector/health`.
pub const PROXY_PREFIX: &str = "/connector";
/// The connector token's `iss` and `aud` as Macro mints them locally (the
/// connector's own run uses the same).
pub const TOKEN_ISSUER: &str = "local";
pub const TOKEN_AUDIENCE: &str = "connector-service-local";
/// Puts every user of the stack on the connector service, PostHog unread.
pub const ROLLOUT_VAR: &str = "CONNECTOR_SERVICE_LOCAL_ROLLOUT";
/// Cognition's events route, in-network.
pub const EVENTS_URL: &str = "http://agent-harness-service:8080/cognition/connectors/events";
/// The fake secrets every definition boots with.
pub const EXAMPLE_SECRETS: &str = "services/connector_service/secrets.example.json";
/// The local key the connector signs its events with and cognition checks
/// them with (`CONNECTOR_EVENTS_SIGNING_SECRET`). Not a secret: local only,
/// and the same as `services/connector_service/local/run.sh`'s.
pub const EVENTS_SIGNING_SECRET: &str = "fake-local-events-signing-secret-not-a-secret";
/// This machine's tailnet host for `--connector-forward tailnet`, when set;
/// otherwise `tailscale status`'s name for it.
pub const TAILNET_HOST_VAR: &str = "MACRO_LOCAL_TAILNET_HOST";
/// Dev's registered public hosts, which a forwarded run pretends to be.
const DEV_PUBLIC_URL: &str = "https://connect.dev.macro.com";
const DEV_LEGACY_PUBLIC_URL: &str = "https://connect-dev.macro.com";
/// The tailnet HTTPS port is the proxy port plus this (the window slot
/// `xtask_ports` keeps free for a hand-added `tailscale serve`).
const TAILNET_PORT_OFFSET: u16 = 40;

const SECRETS_IN_CONTAINER: &str = "/run/connector/secrets.json";
const SEALED_SECRETS_IN_CONTAINER: &str = "/run/connector/secrets.sops.json";
const AGE_KEY_IN_CONTAINER: &str = "/run/connector/age.key";
const BINARY_IN_CONTAINER: &str = "/app/out/connector_service";

/// Which of dev's callback-forward keys a run sits behind.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Forward {
    /// The browser is on this machine: callbacks come back to
    /// `http://localhost:<connector public port>`.
    Localhost,
    /// Callbacks come back to `https://<this machine's tailnet host>:<port>`
    /// ([`tailnet_host`]), a `tailscale serve` mapping of the stack's proxy.
    /// Dev forwards to the host it knows by the forward key
    /// [`forward_key`] makes of it.
    // The option's earlier name, still in stacks recorded before it changed.
    #[serde(alias = "bigpickle")]
    Tailnet,
}

/// A [`Forward`] with what it needs from this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Forwarded {
    Localhost,
    Tailnet { host: String },
}

impl Forwarded {
    /// `forward` on this machine: its tailnet host looked up for `tailnet`.
    fn of(forward: Option<Forward>) -> Result<Option<Self>> {
        Ok(match forward {
            None => None,
            Some(Forward::Localhost) => Some(Self::Localhost),
            Some(Forward::Tailnet) => Some(Self::Tailnet {
                host: tailnet_host()?,
            }),
        })
    }

    /// Dev's forward key for it.
    fn key(&self) -> String {
        match self {
            Self::Localhost => "localhost".to_owned(),
            Self::Tailnet { host } => forward_key(host),
        }
    }
}

/// This machine's tailnet host: [`TAILNET_HOST_VAR`], else the `DNSName`
/// `tailscale status --json` gives itself.
#[expect(
    clippy::disallowed_methods,
    reason = "the operator's shell may name this machine's tailnet host, as it does the age key"
)]
pub fn tailnet_host() -> Result<String> {
    if let Ok(host) = std::env::var(TAILNET_HOST_VAR)
        && !host.trim().is_empty()
    {
        return Ok(host.trim().trim_end_matches('.').to_owned());
    }
    let output = Command::new("tailscale")
        .args(["status", "--json"])
        .output()
        .with_context(|| format!("running tailscale status (or set {TAILNET_HOST_VAR})"))?;
    if !output.status.success() {
        bail!(
            "tailscale status failed (set {TAILNET_HOST_VAR}): {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    own_host(&serde_json::from_slice(&output.stdout)?)
}

/// The host `tailscale status --json` names this machine by.
fn own_host(status: &serde_json::Value) -> Result<String> {
    status["Self"]["DNSName"]
        .as_str()
        .map(|name| name.trim_end_matches('.').to_owned())
        .filter(|name| !name.is_empty())
        .with_context(|| {
            format!("tailscale status names no DNSName for this machine; set {TAILNET_HOST_VAR}")
        })
}

/// Dev's callback-forward key for a tailnet host: its machine name (the
/// first label) without dashes, as dev's forward table keys its tailnet
/// hosts (the connector README). A host dev doesn't list isn't forwarded.
fn forward_key(host: &str) -> String {
    host.split('.')
        .next()
        .unwrap_or(host)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// `run_local`'s connector options. Recorded with the stack, so a later
/// `stack update` regenerates the same env.
#[derive(clap::Args, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorArgs {
    /// Run the connector service behind dev's callback forward, so real
    /// vendors' OAuth flows complete: `localhost` (a browser on this
    /// machine) or `tailnet` (the stack's proxy on this machine's tailnet
    /// host, `MACRO_LOCAL_TAILNET_HOST` or `tailscale status`'s, which then
    /// is the app's and the hosted page's origin). Needs `--connector-secrets`
    /// with dev's OAuth clients.
    #[arg(long, value_enum)]
    pub connector_forward: Option<Forward>,
    /// The connector's secrets JSON (default: its fake
    /// `secrets.example.json`): a plain file outside the repository, or a
    /// SOPS-encrypted one (a top-level `sops` key), which the container
    /// decrypts with `sops exec-file --no-fifo` into its in-memory /tmp
    /// while it runs. The age key is `SOPS_AGE_KEY_FILE`, else
    /// ~/.config/connector-dev/age.key.
    #[arg(long)]
    pub connector_secrets: Option<PathBuf>,
    /// Leave the `connector-service` rollout to PostHog (off on a stack
    /// without its key) instead of on for every user
    /// (`CONNECTOR_SERVICE_LOCAL_ROLLOUT`).
    #[arg(long)]
    #[serde(default)]
    pub no_connector_rollout: bool,
}

/// Where the connector's secrets come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Secrets {
    /// A plain JSON file, mounted as is.
    Plain { file: PathBuf, fingerprint: String },
    /// A SOPS-encrypted file, decrypted inside the container.
    Sealed {
        file: PathBuf,
        age_key: PathBuf,
        sops: PathBuf,
        fingerprint: String,
    },
}

impl Secrets {
    /// The example file, without reading it (rendering compose in tests and
    /// `gen-compose`).
    pub fn example() -> Self {
        Secrets::Plain {
            file: repo_root().join(EXAMPLE_SECRETS),
            fingerprint: String::new(),
        }
    }

    /// Changes whenever the file does: a database whose rows were sealed
    /// under another file's sealer key is dropped ([`ensure_database`]).
    fn fingerprint(&self) -> &str {
        match self {
            Secrets::Plain { fingerprint, .. } | Secrets::Sealed { fingerprint, .. } => fingerprint,
        }
    }
}

impl ConnectorArgs {
    /// The secrets file this run uses, checked: it exists, a plain one with
    /// real values is outside the repository, a sealed one has its age key.
    pub fn secrets(&self) -> Result<Secrets> {
        let given = self
            .connector_secrets
            .clone()
            .unwrap_or_else(|| repo_root().join(EXAMPLE_SECRETS));
        let file = given
            .canonicalize()
            .with_context(|| format!("no connector secrets file {}", given.display()))?;
        let bytes = std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
        let fingerprint = format!("{:x}", Sha256::digest(&bytes));
        let json: serde_json::Value = serde_json::from_slice(&bytes)
            .with_context(|| format!("{} is not JSON", file.display()))?;
        if json.get("sops").is_some() {
            let age_key = age_key_file()?;
            if !age_key.is_file() {
                bail!(
                    "{} is SOPS-encrypted but its age key {} doesn't exist (set SOPS_AGE_KEY_FILE)",
                    file.display(),
                    age_key.display()
                );
            }
            return Ok(Secrets::Sealed {
                file,
                age_key,
                sops: sops_binary()?,
                fingerprint,
            });
        }
        let example = repo_root().join(EXAMPLE_SECRETS).canonicalize().ok();
        if file.starts_with(repo_root().canonicalize().unwrap_or_else(|_| repo_root()))
            && Some(&file) != example.as_ref()
        {
            bail!(
                "keep real connector secrets outside the repository, or SOPS-encrypted: {}",
                file.display()
            );
        }
        Ok(Secrets::Plain { file, fingerprint })
    }
}

/// `SOPS_AGE_KEY_FILE`, else the connector's dev key.
#[expect(
    clippy::disallowed_methods,
    reason = "the operator's shell says where the age key is, as it does for sops itself"
)]
fn age_key_file() -> Result<PathBuf> {
    if let Ok(path) = std::env::var("SOPS_AGE_KEY_FILE")
        && !path.trim().is_empty()
    {
        return Ok(PathBuf::from(path));
    }
    let home = std::env::var("HOME").context("HOME is unset")?;
    Ok(Path::new(&home).join(".config/connector-dev/age.key"))
}

/// `sops` from nixpkgs, a store path the container sees through its
/// `/nix/store` mount.
fn sops_binary() -> Result<PathBuf> {
    let output = Command::new("nix")
        .args(["build", "--no-link", "--print-out-paths", "nixpkgs#sops"])
        .output()
        .context("running `nix build nixpkgs#sops`")?;
    if !output.status.success() {
        bail!(
            "`nix build nixpkgs#sops` failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let out = String::from_utf8(output.stdout)?;
    let path = Path::new(out.lines().last().unwrap_or_default().trim()).join("bin/sops");
    if !path.is_file() {
        bail!("nixpkgs#sops has no {}", path.display());
    }
    Ok(path)
}

/// The stack's origin on the tailnet at `host`, for `--connector-forward
/// tailnet`.
pub fn tailnet_origin(instance: &Instance, host: &str) -> String {
    format!("https://{host}:{}", tailnet_port(instance))
}

fn tailnet_port(instance: &Instance) -> u16 {
    instance.port(Port::Proxy) + TAILNET_PORT_OFFSET
}

/// The connector's env and the values Macro's services need to talk to it,
/// written over `env` (the resolved local env, whose
/// `OVERRIDE_APP_SERVICE_URL` is the stack's app origin).
pub fn write_env(
    instance: &Instance,
    args: &ConnectorArgs,
    env: &mut BTreeMap<String, String>,
) -> Result<()> {
    let keys = token_keys(instance)?;
    env.insert(
        "CONNECTOR_DATABASE_URL".into(),
        format!("postgres://user:password@postgres:5432/{DATABASE}"),
    );
    env.insert(
        "CONNECTOR_KMS_KEY_ID".into(),
        resources::CONNECTOR_KMS_ALIAS.into(),
    );
    env.insert("CONNECTOR_TOKEN_ISSUER".into(), TOKEN_ISSUER.into());
    env.insert("CONNECTOR_TOKEN_AUDIENCE".into(), TOKEN_AUDIENCE.into());
    env.insert("CONNECTOR_TOKEN_PUBLIC_KEYS".into(), keys.public_keys_json);
    env.insert("CONNECTOR_TOKEN_SIGNING_KID".into(), keys.kid);
    env.insert("CONNECTOR_TOKEN_SIGNING_KEY".into(), keys.private_pem);
    env.insert(
        "CONNECTOR_EVENTS_SIGNING_SECRET".into(),
        EVENTS_SIGNING_SECRET.into(),
    );
    env.insert("OVERRIDE_CONNECTOR_EVENTS_URL".into(), EVENTS_URL.into());
    // Every user on the connector service: a local stack has no PostHog
    // project to turn the `connector-service` flag on in. Read by the
    // harness (cognition) and document storage; refused outside local.
    env.insert(ROLLOUT_VAR.into(), (!args.no_connector_rollout).to_string());
    let forwarded = Forwarded::of(args.connector_forward)?;
    for (key, value) in origins(instance, forwarded.as_ref(), env)? {
        env.insert(key.into(), value);
    }
    // Only what this run sets: never a hosted deployment's settings.
    for key in ["CONNECTOR_SECRET_IDS", "CONNECTOR_SESSION_PREFIX"] {
        env.remove(key);
    }
    match callback_forward(instance, forwarded.as_ref()) {
        Some(forward) => {
            env.insert("CONNECTOR_CALLBACK_FORWARD".into(), forward);
        }
        None => {
            env.remove("CONNECTOR_CALLBACK_FORWARD");
        }
    }
    Ok(())
}

/// `CONNECTOR_CALLBACK_FORWARD`: `<key>:<port>`, the port dev sends the
/// browser back to.
fn callback_forward(instance: &Instance, forward: Option<&Forwarded>) -> Option<String> {
    let forward = forward?;
    let port = match forward {
        Forwarded::Localhost => instance.port(Port::ConnectorPublic),
        Forwarded::Tailnet { .. } => tailnet_port(instance),
    };
    Some(format!("{}:{port}", forward.key()))
}

/// The connector's public, legacy and hosted origins, and (behind the
/// tailnet) the app origin. Unforwarded, all three are the stack's app
/// origin, so the hosted page and the finished flow share the browser's one
/// origin. Forwarded, vendors get dev's registered hosts and the browser is
/// sent to this run.
fn origins(
    instance: &Instance,
    forward: Option<&Forwarded>,
    env: &BTreeMap<String, String>,
) -> Result<Vec<(&'static str, String)>> {
    let app = env
        .get("OVERRIDE_APP_SERVICE_URL")
        .cloned()
        .context("the local env has no OVERRIDE_APP_SERVICE_URL")?;
    Ok(match forward {
        None => vec![
            ("OVERRIDE_CONNECTOR_PUBLIC_URL", app.clone()),
            ("OVERRIDE_CONNECTOR_LEGACY_PUBLIC_URL", app.clone()),
            ("OVERRIDE_CONNECTOR_HOSTED_URL", app),
        ],
        Some(Forwarded::Localhost) => vec![
            ("OVERRIDE_CONNECTOR_PUBLIC_URL", DEV_PUBLIC_URL.into()),
            (
                "OVERRIDE_CONNECTOR_LEGACY_PUBLIC_URL",
                DEV_LEGACY_PUBLIC_URL.into(),
            ),
            (
                "OVERRIDE_CONNECTOR_HOSTED_URL",
                format!("http://localhost:{}", instance.port(Port::ConnectorPublic)),
            ),
        ],
        Some(Forwarded::Tailnet { host }) => {
            let origin = tailnet_origin(instance, host);
            vec![
                ("OVERRIDE_CONNECTOR_PUBLIC_URL", DEV_PUBLIC_URL.into()),
                (
                    "OVERRIDE_CONNECTOR_LEGACY_PUBLIC_URL",
                    DEV_LEGACY_PUBLIC_URL.into(),
                ),
                ("OVERRIDE_CONNECTOR_HOSTED_URL", origin.clone()),
                // A finished flow lands on the origin the browser signed in on.
                ("OVERRIDE_APP_SERVICE_URL", origin),
            ]
        }
    })
}

/// The instance's connector-token key pair.
struct TokenKeys {
    kid: String,
    private_pem: String,
    /// `[{"kid", "pem"}]`, as `CONNECTOR_TOKEN_PUBLIC_KEYS` takes it.
    public_keys_json: String,
}

/// Made once per instance (a P-256 PKCS#8 key), kept in its artifact dir.
fn token_keys(instance: &Instance) -> Result<TokenKeys> {
    let dir = instance.ensure_artifact_dir()?.join("connector");
    std::fs::create_dir_all(&dir)?;
    let private = dir.join("connector-token.key.pem");
    if !private.exists() {
        let status = Command::new("openssl")
            .args([
                "genpkey",
                "-algorithm",
                "EC",
                "-pkeyopt",
                "ec_paramgen_curve:P-256",
                "-out",
            ])
            .arg(&private)
            .stderr(std::process::Stdio::null())
            .status()
            .context("generating the local connector token key (run inside nix develop)")?;
        if !status.success() {
            bail!("openssl failed generating the local connector token key");
        }
    }
    let public = Command::new("openssl")
        .args(["pkey", "-pubout", "-in"])
        .arg(&private)
        .output()
        .context("deriving the local connector token public key")?;
    if !public.status.success() {
        bail!("openssl failed deriving the local connector token public key");
    }
    let kid = format!("local-{}", instance.name());
    let public_keys_json = serde_json::json!([{
        "kid": kid,
        "pem": String::from_utf8(public.stdout)?,
    }])
    .to_string();
    Ok(TokenKeys {
        kid,
        private_pem: std::fs::read_to_string(&private)?,
        public_keys_json,
    })
}

/// The connector's vault key in the stack's LocalStack: a fixed key id and
/// key material, so the key behind [`resources::CONNECTOR_KMS_ALIAS`] is the
/// same after a restart (LocalStack keeps no KMS state) and the rows the
/// connector sealed before it still open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KmsKey {
    /// The key id (LocalStack's `_custom_id_` tag).
    pub id: String,
    /// 32 bytes, base64 (LocalStack's `_custom_key_material_` tag).
    pub material: String,
}

/// The instance's vault key, its material made once in its artifact dir.
pub fn kms_key(instance: &Instance) -> Result<KmsKey> {
    let dir = instance.ensure_artifact_dir()?.join("connector");
    kms_key_in(&dir)
}

/// [`kms_key`] for the material file in `dir`: made when missing, kept
/// otherwise. The id is derived from the material, so each instance's key
/// differs, and new material is a new key rather than the old id opening
/// nothing.
fn kms_key_in(dir: &Path) -> Result<KmsKey> {
    std::fs::create_dir_all(dir)?;
    let file = dir.join("kms-key-material");
    if !file.exists() {
        let output = Command::new("openssl")
            .args(["rand", "-base64", "32"])
            .output()
            .context("generating the local connector KMS key material (run inside nix develop)")?;
        if !output.status.success() {
            bail!("openssl failed generating the local connector KMS key material");
        }
        std::fs::write(&file, &output.stdout)
            .with_context(|| format!("writing {}", file.display()))?;
    }
    let material = std::fs::read_to_string(&file)
        .with_context(|| format!("reading {}", file.display()))?
        .trim()
        .to_owned();
    // 32 bytes are 44 base64 characters, one `=` of padding.
    if material.len() != 44 || !material.ends_with('=') || material.ends_with("==") {
        bail!(
            "{} is not 32 bytes of base64; delete it to make a new key (rows sealed under the old one won't open)",
            file.display()
        );
    }
    let digest = Sha256::digest(material.as_bytes());
    let id = uuid::Uuid::from_slice(&digest[..16])?.to_string();
    Ok(KmsKey { id, material })
}

/// The connector's compose service, over the generic Rust service `service`
/// (runtime image, `/app/out` and `/nix/store` mounts): its two ports, its
/// secrets file, and for a SOPS file the `sops exec-file` wrapper. `/tmp` is
/// in memory, so a decrypted copy never touches disk and goes with the
/// container.
pub fn customize(service: &mut dct::Service, secrets: &Secrets) {
    let mut environment: Vec<(String, String)> = vec![
        ("PORT".into(), PRIVATE_PORT.to_string()),
        ("PUBLIC_PORT".into(), PUBLIC_PORT.to_string()),
    ];
    match secrets {
        Secrets::Plain { file, .. } => {
            environment.push((
                "CONNECTOR_LOCAL_SECRETS_FILE".into(),
                SECRETS_IN_CONTAINER.into(),
            ));
            service.volumes.push(dct::Volumes::Simple(format!(
                "{}:{SECRETS_IN_CONTAINER}:ro",
                file.display()
            )));
        }
        Secrets::Sealed {
            file,
            age_key,
            sops,
            ..
        } => {
            environment.push(("SOPS_AGE_KEY_FILE".into(), AGE_KEY_IN_CONTAINER.into()));
            service.volumes.push(dct::Volumes::Simple(format!(
                "{}:{SEALED_SECRETS_IN_CONTAINER}:ro",
                file.display()
            )));
            service.volumes.push(dct::Volumes::Simple(format!(
                "{}:{AGE_KEY_IN_CONTAINER}:ro",
                age_key.display()
            )));
            service.command = Some(dct::Command::Args(vec![
                sops.display().to_string(),
                "exec-file".into(),
                "--no-fifo".into(),
                "--filename".into(),
                "secrets.json".into(),
                SEALED_SECRETS_IN_CONTAINER.into(),
                format!("CONNECTOR_LOCAL_SECRETS_FILE={{}} exec {BINARY_IN_CONTAINER}"),
            ]));
        }
    }
    match &mut service.environment {
        dct::Environment::KvPair(map) => {
            for (key, value) in environment {
                map.insert(key, Some(dct::SingleValue::String(value)));
            }
        }
        dct::Environment::List(list) => {
            for (key, value) in environment {
                list.retain(|entry| entry.split('=').next() != Some(key.as_str()));
                list.push(format!("{key}={value}"));
            }
        }
    }
    service.tmpfs = Some(dct::Tmpfs::Simple("/tmp".into()));
}

/// Its host ports: the private API (for `curl` and the `connector` CLI) and
/// the public pages (where `--connector-forward localhost` sends callbacks).
pub fn published_ports(instance: &Instance) -> Vec<String> {
    vec![
        format!("{}:{PRIVATE_PORT}", instance.port(Port::ConnectorService)),
        format!("{}:{PUBLIC_PORT}", instance.port(Port::ConnectorPublic)),
    ]
}

/// The connector database's URL from the host.
fn host_database_url(instance: &Instance) -> String {
    format!(
        "postgres://user:password@localhost:{}/{DATABASE}",
        instance.port(Port::Postgres)
    )
}

/// Create the connector database (the service migrates it at boot). Rows
/// sealed under another secrets file's sealer key can't be opened, so when
/// the file changed since the last run the database starts over.
pub fn ensure_database(stage: &Stage, instance: &Instance, secrets: &Secrets) -> Result<()> {
    let url = host_database_url(instance);
    let marker = instance
        .ensure_artifact_dir()?
        .join("connector/secrets-fingerprint");
    let previous = std::fs::read_to_string(&marker).ok();
    if previous
        .as_deref()
        .is_some_and(|p| p != secrets.fingerprint())
    {
        let mut drop = Command::new("sqlx");
        drop.args(["database", "drop", "-y", "-f"])
            .env("DATABASE_URL", &url);
        stage.run(
            "Dropping the connector database (its secrets file changed)",
            &mut drop,
        )?;
    }
    let mut create = Command::new("sqlx");
    create
        .args(["database", "create"])
        .env("DATABASE_URL", &url);
    stage.run("Creating the connector database (if needed)", &mut create)?;
    if let Some(dir) = marker.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&marker, secrets.fingerprint())?;
    Ok(())
}

/// Put the stack's proxy on the tailnet at [`tailnet_origin`] for
/// `--connector-forward tailnet`. Serve, never Funnel: a local stack's
/// login has no password.
pub fn ensure_tailnet(stage: &Stage, instance: &Instance) -> Result<()> {
    let host = tailnet_host()?;
    let mut serve = Command::new("tailscale");
    serve
        .arg("serve")
        .arg("--bg")
        .arg(format!("--https={}", tailnet_port(instance)))
        .arg(format!(
            "https+insecure://127.0.0.1:{}",
            instance.port(Port::Proxy)
        ));
    stage.run(
        &format!("Serving the stack on {}", tailnet_origin(instance, &host)),
        &mut serve,
    )
}

/// Remove [`ensure_tailnet`]'s mapping, if it is this instance's.
pub fn remove_tailnet(instance: &Instance) {
    let port = tailnet_port(instance);
    let target = format!("https+insecure://127.0.0.1:{}", instance.port(Port::Proxy));
    let ours = Command::new("tailscale")
        .args(["serve", "status", "--json"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| serde_json::from_slice::<serde_json::Value>(&output.stdout).ok())
        .is_some_and(|status| serves(&status, port, &target));
    if ours {
        let _ = Command::new("tailscale")
            .args(["serve", &format!("--https={port}"), "off"])
            .status();
    }
}

/// Whether `tailscale serve status --json` maps `port`'s root to `target`.
fn serves(status: &serde_json::Value, port: u16, target: &str) -> bool {
    status["Web"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(host, _)| host.ends_with(&format!(":{port}")))
        .any(|(_, web)| web["Handlers"]["/"]["Proxy"].as_str() == Some(target))
}
