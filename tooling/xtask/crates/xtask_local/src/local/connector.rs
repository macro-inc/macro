//! The connector service (Macro Connect) in a local stack, built from a
//! checkout of macro-inc/connect, with the stack as its OAuth client
//! `macro-local`.
//!
//! `MACRO_LOCAL_CONNECTOR=<checkout> just run_local` turns it on. At env
//! resolution ([`env`]) this module makes the instance's client key (a P-256
//! PKCS#8 PEM in the artifact dir, made once), writes the connector's
//! `config/clients/local.toml` with `macro-local` registered for this stack
//! (its key, and the redirect URI `<frontend origin>/app/connectors/callback`),
//! and gives the services the client settings. [`build_image`] builds the
//! checkout's own Dockerfile with that file swapped in (nothing in the
//! checkout changes), and [`services`] adds the connector and its own
//! Postgres to the compose file. The vault key is LocalStack's
//! [`resources::CONNECTOR_KMS_ALIAS`].
//!
//! By default the connector serves its fake vendor (`fake-mcp`, the app
//! `fake`), so a connect needs no vendor login. `MACRO_LOCAL_CONNECTOR_SECRETS`
//! names a provider secrets JSON (plain, outside the repository) for real
//! vendors; `MACRO_LOCAL_CONNECTOR_FORWARD=localhost` puts the connector
//! behind dev's callback forward, posing as dev's public host, so real
//! vendors' OAuth callbacks come back (the connector README's "Testing
//! against real vendors").

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use docker_compose_types as dct;
use p256::ecdsa::SigningKey;
use p256::pkcs8::{DecodePrivateKey as _, EncodePrivateKey as _, LineEnding};

use super::Mode;
use super::instance::{Instance, Port};
use super::resources;

#[cfg(test)]
mod test;

/// The env key naming the macro-inc/connect checkout; unset or blank: no
/// connector.
pub const CHECKOUT_VAR: &str = "MACRO_LOCAL_CONNECTOR";
/// A provider secrets JSON for real vendors.
pub const SECRETS_VAR: &str = "MACRO_LOCAL_CONNECTOR_SECRETS";
/// `localhost`: run behind dev's callback forward (real vendors).
pub const FORWARD_VAR: &str = "MACRO_LOCAL_CONNECTOR_FORWARD";
/// The compose service, and its name on the services network.
pub const SERVICE: &str = "connector";
/// The connector's own Postgres.
pub const DB_SERVICE: &str = "connector_db";
/// The connector's Postgres on the services network.
const DB_HOST: &str = "connector-db";
/// Macro's client id at the connector.
pub const CLIENT_ID: &str = "macro-local";
/// The private API's container port.
const PRIVATE_PORT: u16 = 8080;
/// The public pages' container port.
const PUBLIC_PORT: u16 = 18080;
/// The web app's page the connector sends the browser back to.
const CALLBACK_PATH: &str = "/app/connectors/callback";
/// The switch that makes the connector serve its fake vendor (local only).
const FAKE_VENDOR_VAR: &str = "CONNECTOR_FAKE_VENDOR";
/// Dev's public hosts, which a forwarded run poses as.
const DEV_PUBLIC_URL: &str = "https://connect.dev.macro.com";
const DEV_LEGACY_PUBLIC_URL: &str = "https://connect-dev.macro.com";

/// The env keys the services read; present (blank) in every local env so a
/// developer's process env can set [`CHECKOUT_VAR`] and friends.
pub fn defaults() -> BTreeMap<String, String> {
    [CHECKOUT_VAR, SECRETS_VAR, FORWARD_VAR]
        .into_iter()
        .map(|key| (key.to_owned(), String::new()))
        .collect()
}

fn value<'a>(env: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    env.get(key)
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
}

/// The checkout, when this stack runs the connector.
pub fn checkout(mode: Mode, env: &BTreeMap<String, String>) -> Option<PathBuf> {
    if !mode.spec().runs_local_infra {
        return None;
    }
    value(env, CHECKOUT_VAR).map(expand_home)
}

fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), dirs_home()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(path),
    }
}

/// A developer's `~` in the checkout path is their shell's home.
fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn forwarded(env: &BTreeMap<String, String>) -> Result<bool> {
    match value(env, FORWARD_VAR) {
        None => Ok(false),
        Some("localhost") => Ok(true),
        Some(other) => bail!("{FORWARD_VAR}={other}: only `localhost` is supported"),
    }
}

fn state_dir(instance: &Instance) -> PathBuf {
    instance.artifact_dir().join("connector")
}

/// The connector's issuer as Macro pins it, and where the browser reaches
/// its public pages.
fn origins(instance: &Instance, forward: bool) -> (String, String) {
    let hosted = format!("http://localhost:{}", instance.port(Port::Connector));
    let issuer = if forward {
        DEV_PUBLIC_URL.to_owned()
    } else {
        hosted.clone()
    };
    (issuer, hosted)
}

/// The instance's client key, made once: a P-256 PKCS#8 PEM.
fn client_key(instance: &Instance) -> Result<SigningKey> {
    let path = state_dir(instance).join("macro-local.private.pem");
    if let Ok(pem) = std::fs::read_to_string(&path) {
        return SigningKey::from_pkcs8_pem(&pem).context("reading the connector client key");
    }
    let key = loop {
        if let Ok(key) = SigningKey::from_slice(&rand::random::<[u8; 32]>()) {
            break key;
        }
    };
    let pem = key
        .to_pkcs8_pem(LineEnding::LF)
        .context("encoding the connector client key")?;
    std::fs::create_dir_all(state_dir(instance))?;
    write_private(&path, pem.as_bytes())?;
    Ok(key)
}

fn write_private(path: &Path, contents: &[u8]) -> Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?
        .write_all(contents)
        .with_context(|| format!("writing {}", path.display()))
}

/// The `kid` the connector pins the instance's key under.
fn kid(instance: &Instance) -> String {
    format!("test-local-macro-{}", instance.name())
}

/// The key's public half as the connector's client config spells it.
fn public_jwk(key: &SigningKey, kid: &str) -> toml_edit::InlineTable {
    let point = key.verifying_key().to_encoded_point(false);
    let coordinate = |bytes: Option<&p256::FieldBytes>| {
        bytes
            .map(|bytes| URL_SAFE_NO_PAD.encode(bytes))
            .unwrap_or_default()
    };
    let mut jwk = toml_edit::InlineTable::new();
    jwk.insert("kid", kid.into());
    jwk.insert("kty", "EC".into());
    jwk.insert("crv", "P-256".into());
    jwk.insert("x", coordinate(point.x()).into());
    jwk.insert("y", coordinate(point.y()).into());
    jwk
}

/// The checkout's `config/clients/local.toml` with `macro-local` registered
/// for this stack: its key and redirect URI, and no event endpoint (the
/// connector can't reach the stack's https proxy from its container).
pub fn clients_toml(
    original: &str,
    redirect_uri: &str,
    jwk: toml_edit::InlineTable,
) -> Result<String> {
    let mut document: toml_edit::DocumentMut = original
        .parse()
        .context("the connector's local.toml doesn't parse")?;
    let clients = document
        .get_mut("client")
        .and_then(|item| item.as_array_of_tables_mut())
        .context("the connector's local.toml has no [[client]]")?;
    let client = clients
        .iter_mut()
        .find(|client| client.get("id").and_then(|id| id.as_str()) == Some(CLIENT_ID))
        .with_context(|| format!("the connector's local.toml has no client {CLIENT_ID}"))?;
    let mut redirects = toml_edit::Array::new();
    redirects.push(redirect_uri);
    client.insert("redirect_uris", toml_edit::value(redirects));
    let mut keys = toml_edit::Array::new();
    keys.push(jwk);
    client.insert("keys", toml_edit::value(keys));
    client.remove("event_endpoint");
    Ok(document.to_string())
}

/// What the services need to be `macro-local`, and the files the image and
/// the compose service read. Called once the rest of the env is resolved.
pub fn env(
    instance: &Instance,
    checkout: &Path,
    env: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>> {
    let forward = forwarded(env)?;
    let frontend = env
        .get("FRONTEND_ORIGIN")
        .context("the connector needs the stack's FRONTEND_ORIGIN")?;
    let redirect_uri = format!("{}{CALLBACK_PATH}", frontend.trim_end_matches('/'));
    let key = client_key(instance)?;
    let kid = kid(instance);

    let original = std::fs::read_to_string(checkout.join("config/clients/local.toml"))
        .with_context(|| format!("{} is not a macro-inc/connect checkout", checkout.display()))?;
    let clients = clients_toml(&original, &redirect_uri, public_jwk(&key, &kid))?;
    let clients_dir = state_dir(instance).join("clients");
    std::fs::create_dir_all(&clients_dir)?;
    std::fs::write(clients_dir.join("local.toml"), clients)?;

    let settings = Settings {
        checkout: checkout.to_path_buf(),
        forward,
        secrets: value(env, SECRETS_VAR).map(expand_home),
    };
    std::fs::write(
        state_dir(instance).join("settings.json"),
        serde_json::to_vec_pretty(&settings)?,
    )?;

    let (issuer, hosted) = origins(instance, forward);
    let pem = key.to_pkcs8_pem(LineEnding::LF)?;
    let mut out = BTreeMap::from([
        ("CONNECTOR_CLIENT_ID".to_owned(), CLIENT_ID.to_owned()),
        ("CONNECTOR_SIGNING_KID".to_owned(), kid),
        ("CONNECTOR_SIGNING_KEY".to_owned(), pem.replace('\n', "\\n")),
        ("OVERRIDE_CONNECTOR_ISSUER_URL".to_owned(), issuer),
        (
            "OVERRIDE_CONNECTOR_API_URL".to_owned(),
            format!("http://{SERVICE}:{PRIVATE_PORT}"),
        ),
        ("CONNECT_V2_LOCAL_ROLLOUT".to_owned(), "true".to_owned()),
        // Nango still needs a developer's NANGO_SECRET_KEY to come on.
        ("NANGO_LOCAL_ROLLOUT".to_owned(), "true".to_owned()),
        // Composio still needs a developer's COMPOSIO_API_KEY to come on.
        ("COMPOSIO_LOCAL_ROLLOUT".to_owned(), "true".to_owned()),
        (
            "CONNECTOR_GRANT_KMS_KEY_ID".to_owned(),
            resources::CONNECTOR_GRANT_KMS_ALIAS.to_owned(),
        ),
    ]);
    if forward {
        // The connector poses as dev's host; the browser still goes to it here.
        out.insert("CONNECTOR_AUTHORIZE_ORIGIN".to_owned(), hosted);
    }
    Ok(out)
}

fn image_tag(instance: &Instance) -> String {
    format!("macro-local-connector:{}", instance.name())
}

/// Build the connector's image from `checkout`'s own Dockerfile, with the
/// client config [`env`] wrote in place of the checkout's.
fn build_image(instance: &Instance, checkout: &Path) -> Result<()> {
    let dockerfile_path = checkout.join("services/connector_service/Dockerfile");
    let dockerfile = std::fs::read_to_string(&dockerfile_path)
        .with_context(|| format!("reading {}", dockerfile_path.display()))?;
    let patched = swap_client_config(&dockerfile)?;
    let state = state_dir(instance);
    std::fs::write(state.join("Dockerfile"), patched)?;
    // BuildKit reads the ignore file beside the Dockerfile it is given.
    let ignore = checkout.join("services/connector_service/Dockerfile.dockerignore");
    if ignore.exists() {
        std::fs::copy(ignore, state.join("Dockerfile.dockerignore"))?;
    }
    let status = Command::new("docker")
        .args(["build", "--quiet", "-f"])
        .arg(state.join("Dockerfile"))
        .arg("--build-context")
        .arg(format!("macroclients={}", state.join("clients").display()))
        // The fake vendor is compiled in only on request.
        .args(["--build-arg", "CONNECTOR_FEATURES=fake-vendor"])
        .args(["-t", &image_tag(instance)])
        .arg(checkout)
        .status()
        .context("running docker build for the connector")?;
    if !status.success() {
        bail!(
            "building the connector image from {} failed",
            checkout.display()
        );
    }
    Ok(())
}

/// `dockerfile` with the stack's client config copied over the checkout's,
/// right after the source is copied in.
pub fn swap_client_config(dockerfile: &str) -> Result<String> {
    let mut out = String::new();
    let mut swapped = false;
    for line in dockerfile.lines() {
        out.push_str(line);
        out.push('\n');
        if !swapped && line.trim() == "COPY . ." {
            out.push_str("COPY --from=macroclients local.toml config/clients/local.toml\n");
            swapped = true;
        }
    }
    if !swapped {
        bail!("the connector's Dockerfile has no `COPY . .` to follow");
    }
    Ok(out)
}

/// What [`env`] decided, for the compose file and the image.
#[derive(serde::Serialize, serde::Deserialize)]
struct Settings {
    checkout: PathBuf,
    forward: bool,
    secrets: Option<PathBuf>,
}

fn settings(instance: &Instance) -> Result<Settings> {
    let path = state_dir(instance).join("settings.json");
    let raw = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    Ok(serde_json::from_slice(&raw)?)
}

/// Build the image and answer the connector and its Postgres, for the
/// compose file.
pub fn services(
    instance: &Instance,
    network: impl Fn(&str) -> dct::Networks,
) -> Result<Vec<(String, dct::Service)>> {
    let Settings {
        checkout,
        forward,
        secrets,
    } = settings(instance)?;
    build_image(instance, &checkout)?;
    let (issuer, hosted) = origins(instance, forward);
    let nonce_key = nonce_key(instance)?;
    let mut environment = vec![
        ("CONNECTOR_ENV", "local".to_owned()),
        ("RUST_LOG", "info".to_owned()),
        ("PORT", PRIVATE_PORT.to_string()),
        ("PUBLIC_PORT", PUBLIC_PORT.to_string()),
        ("CONNECTOR_ISSUER", issuer),
        (
            "CONNECTOR_API_ORIGIN",
            format!("http://{SERVICE}:{PRIVATE_PORT}"),
        ),
        (
            "CONNECTOR_DATABASE_URL",
            format!("postgres://postgres@{DB_HOST}:5432/postgres"),
        ),
        ("PGPASSWORD", "password".to_owned()),
        (
            "CONNECTOR_KMS_KEY_ID",
            resources::CONNECTOR_KMS_ALIAS.to_owned(),
        ),
        ("LOCAL_AWS_URL", "http://localstack:4566".to_owned()),
        ("AWS_ACCESS_KEY_ID", "test".to_owned()),
        ("AWS_SECRET_ACCESS_KEY", "test".to_owned()),
        ("AWS_REGION", "us-east-1".to_owned()),
        ("CONNECTOR_DPOP_NONCE_KEY", nonce_key),
        (
            "CONNECTOR_LOCAL_SECRETS_FILE",
            "/run/connector/secrets.json".to_owned(),
        ),
        ("OVERRIDE_CONNECTOR_HOSTED_URL", hosted),
    ];
    if forward {
        environment.extend([
            ("OVERRIDE_CONNECTOR_PUBLIC_URL", DEV_PUBLIC_URL.to_owned()),
            (
                "OVERRIDE_CONNECTOR_LEGACY_PUBLIC_URL",
                DEV_LEGACY_PUBLIC_URL.to_owned(),
            ),
            (
                "CONNECTOR_CALLBACK_FORWARD",
                format!("localhost:{}", instance.port(Port::Connector)),
            ),
        ]);
    }
    let secrets = match secrets {
        Some(path) => path,
        None => {
            // The fake vendor needs no secrets; the checkout's example file
            // is the shape the boot checks.
            environment.push((FAKE_VENDOR_VAR, "true".to_owned()));
            checkout.join("services/connector_service/secrets.example.json")
        }
    };
    let connector = dct::Service {
        image: Some(image_tag(instance)),
        environment: dct::Environment::KvPair(
            environment
                .into_iter()
                .map(|(key, value)| (key.to_owned(), Some(dct::SingleValue::String(value))))
                .collect(),
        ),
        volumes: vec![dct::Volumes::Simple(format!(
            "{}:/run/connector/secrets.json:ro",
            secrets.display()
        ))],
        ports: dct::Ports::Short(vec![format!(
            "127.0.0.1:{}:{PUBLIC_PORT}",
            instance.port(Port::Connector)
        )]),
        depends_on: dct::DependsOnOptions::Simple(vec![DB_SERVICE.to_owned()]),
        // It exits when its database isn't up yet; try again.
        restart: Some("on-failure".to_owned()),
        // As this user, so it reads the secrets file this user owns (0600).
        // SAFETY: getuid and getgid cannot fail.
        user: Some(unsafe { format!("{}:{}", libc::getuid(), libc::getgid()) }),
        networks: network(SERVICE),
        ..Default::default()
    };
    let db = dct::Service {
        image: Some("postgres:16".to_owned()),
        environment: dct::Environment::KvPair(
            [(
                "POSTGRES_PASSWORD".to_owned(),
                Some(dct::SingleValue::String("password".to_owned())),
            )]
            .into_iter()
            .collect(),
        ),
        networks: network(DB_HOST),
        ..Default::default()
    };
    Ok(vec![
        (SERVICE.to_owned(), connector),
        (DB_SERVICE.to_owned(), db),
    ])
}

/// The DPoP nonce key: random per instance, made once.
fn nonce_key(instance: &Instance) -> Result<String> {
    let path = state_dir(instance).join("dpop-nonce-key");
    if let Ok(key) = std::fs::read_to_string(&path) {
        return Ok(key.trim().to_owned());
    }
    let key: String = rand::random::<[u8; 32]>()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    std::fs::create_dir_all(state_dir(instance))?;
    write_private(&path, key.as_bytes())?;
    Ok(key)
}

/// What the run prints about the connector.
pub fn summary(instance: &Instance) -> Option<String> {
    let forward = settings(instance).ok()?.forward;
    let (issuer, hosted) = origins(instance, forward);
    Some(format!(
        "{hosted} (issuer {issuer}, client {CLIENT_ID}, kid {})",
        kid(instance)
    ))
}
