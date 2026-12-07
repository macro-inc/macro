//! `keygen` and `mint-token`: connector tokens for local runs.
//!
//! `keygen --out <dir>` writes, refusing to overwrite:
//! - `connector-token.key.pem`: the PKCS#8 private key (mode 0600);
//! - `connector-token.pub.pem`: the SPKI public key;
//! - `public-keys.json`: `[{"kid": .., "pem": ..}]`, the value of the
//!   service's `CONNECTOR_TOKEN_PUBLIC_KEYS`.
//!
//! `mint-token` signs with that private key and prints the bearer. It
//! refuses unless `ENVIRONMENT=local`: hosted tokens are minted by the
//! services that hold the KMS key, never by hand.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Args;
use connector_token::{Claims, Issue, MAX_LIFETIME_SECS, PemSigner, PublicKey, generate_keypair};
use macro_env::Environment;
use macro_env_var::maybe_env_vars;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use uuid::Uuid;

/// The private key's file name in `keygen`'s directory.
pub(crate) const PRIVATE_KEY_FILE: &str = "connector-token.key.pem";
/// The public key's file name.
pub(crate) const PUBLIC_KEY_FILE: &str = "connector-token.pub.pem";
/// The `CONNECTOR_TOKEN_PUBLIC_KEYS` value's file name.
pub(crate) const PUBLIC_KEYS_JSON_FILE: &str = "public-keys.json";
/// The issuer Macro's local stack mints connector tokens as (its
/// `MACRO_API_TOKEN_ISSUER`), and so the local service's
/// `CONNECTOR_TOKEN_ISSUER`.
pub(crate) const LOCAL_ISSUER: &str = "local";
/// The local service's `CONNECTOR_TOKEN_AUDIENCE`.
pub(crate) const LOCAL_AUDIENCE: &str = "connector-service-local";
/// The `kid` a local key gets unless told otherwise.
pub(crate) const DEFAULT_KID: &str = "local";

maybe_env_vars! {
    /// The issuer the service expects; `mint-token`'s default `--issuer`.
    struct ConnectorTokenIssuer;
    /// The audience the service expects; `mint-token`'s default `--audience`.
    struct ConnectorTokenAudience;
}

/// `connector keygen`.
#[derive(Args, Debug)]
pub(crate) struct KeygenArgs {
    /// The directory to write the key pair into (created if missing). Keep
    /// it outside the repository.
    #[arg(long)]
    out: PathBuf,
    /// The key's ID (`kid`).
    #[arg(long, default_value = DEFAULT_KID)]
    kid: String,
}

/// `connector mint-token`.
#[derive(Args, Debug)]
pub(crate) struct MintTokenArgs {
    /// The PKCS#8 private key PEM (`keygen`'s `connector-token.key.pem`).
    #[arg(long)]
    key: PathBuf,
    /// The key's ID, as in the service's `CONNECTOR_TOKEN_PUBLIC_KEYS`.
    #[arg(long, default_value = DEFAULT_KID)]
    kid: String,
    /// The Macro user the token acts for: `macro|<email>`.
    #[arg(long)]
    user: String,
    /// The agent acting for the user.
    #[arg(long)]
    agent: Option<Uuid>,
    /// The agent session the call is part of.
    #[arg(long)]
    agent_session: Option<Uuid>,
    /// The routine the call is part of.
    #[arg(long)]
    routine: Option<Uuid>,
    /// Lifetime in seconds (at most 300).
    #[arg(long, default_value_t = MAX_LIFETIME_SECS)]
    ttl: u64,
    /// `iss`; defaults to `CONNECTOR_TOKEN_ISSUER`, else `local`.
    #[arg(long)]
    issuer: Option<String>,
    /// `aud`; defaults to `CONNECTOR_TOKEN_AUDIENCE`, else
    /// `connector-service-local`.
    #[arg(long)]
    audience: Option<String>,
}

pub(crate) fn keygen(args: KeygenArgs) -> Result<(), Report> {
    if args.kid.is_empty() {
        return Err(report!("--kid is empty"));
    }
    std::fs::create_dir_all(&args.out)?;
    let private = args.out.join(PRIVATE_KEY_FILE);
    let public = args.out.join(PUBLIC_KEY_FILE);
    let json = args.out.join(PUBLIC_KEYS_JSON_FILE);
    for path in [&private, &public, &json] {
        if path.exists() {
            return Err(report!("refusing to overwrite an existing key file")
                .attach(path.display().to_string()));
        }
    }

    let pair = generate_keypair()?;
    let keys = vec![PublicKey {
        kid: args.kid,
        pem: pair.public_pem.clone(),
    }];
    write_new(&private, pair.private_pem.as_bytes(), 0o600)?;
    write_new(&public, pair.public_pem.as_bytes(), 0o644)?;
    write_new(&json, serde_json::to_string(&keys)?.as_bytes(), 0o644)?;
    println!("{}", private.display());
    println!("{}", public.display());
    println!("{}", json.display());
    Ok(())
}

/// Creates `path` (never overwriting) with `mode`, holding `bytes`.
fn write_new(path: &Path, bytes: &[u8], mode: u32) -> Result<(), Report> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)?;
    file.write_all(bytes)?;
    Ok(())
}

pub(crate) async fn mint_token(args: MintTokenArgs) -> Result<(), Report> {
    let minter = LocalMinter::load(&args.key, args.kid, args.issuer, args.audience)?;
    let user = parse_user(&args.user)?;
    let token = minter
        .mint(
            user,
            Scope {
                agent: args.agent,
                agent_session: args.agent_session,
                routine: args.routine,
            },
            args.ttl,
        )
        .await?;
    println!("{token}");
    Ok(())
}

/// `macro|<email>` as a Macro user ID.
pub(crate) fn parse_user(user: &str) -> Result<MacroUserIdStr<'static>, Report> {
    Ok(MacroUserIdStr::parse_from_str(user)
        .map_err(|_| report!("--user is not a Macro user ID (macro|<email>)"))?
        .into_owned())
}

/// The agent, session and routine a token names besides its user.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Scope {
    pub(crate) agent: Option<Uuid>,
    pub(crate) agent_session: Option<Uuid>,
    pub(crate) routine: Option<Uuid>,
}

/// Mints connector tokens with a local private key: `mint-token`, and the
/// `client` group, which mints a fresh one per call. Refuses unless
/// `ENVIRONMENT=local`.
pub(crate) struct LocalMinter {
    signer: PemSigner,
    issuer: String,
    audience: String,
}

impl LocalMinter {
    /// The key at `key` (`keygen`'s PKCS#8 PEM) under `kid`; `issuer` and
    /// `audience` default to `CONNECTOR_TOKEN_ISSUER` / `_AUDIENCE`, then to
    /// the local stack's values ([`LOCAL_ISSUER`], [`LOCAL_AUDIENCE`]).
    pub(crate) fn load(
        key: &Path,
        kid: String,
        issuer: Option<String>,
        audience: Option<String>,
    ) -> Result<Self, Report> {
        match Environment::new_from_env() {
            Ok(Environment::Local) => {}
            _ => {
                return Err(report!(
                    "minting runs only with ENVIRONMENT=local; hosted connector tokens are \
                     minted by the services holding the KMS key"
                ));
            }
        }
        let issuer = issuer
            .or_else(|| ConnectorTokenIssuer::new().map(|v| v.as_ref().to_owned()))
            .unwrap_or_else(|| LOCAL_ISSUER.to_owned());
        let audience = audience
            .or_else(|| ConnectorTokenAudience::new().map(|v| v.as_ref().to_owned()))
            .unwrap_or_else(|| LOCAL_AUDIENCE.to_owned());
        let pem = std::fs::read_to_string(key)?;
        let signer = PemSigner::from_pkcs8_pem(kid, &pem)?;
        Ok(LocalMinter {
            signer,
            issuer,
            audience,
        })
    }

    /// A token for `user` (and `scope`) living `ttl_secs` (at most
    /// `MAX_LIFETIME_SECS`) from now.
    pub(crate) async fn mint(
        &self,
        user: MacroUserIdStr<'static>,
        scope: Scope,
        ttl_secs: u64,
    ) -> Result<String, Report> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let claims = Claims::issue(
            Issue {
                issuer: self.issuer.clone(),
                audience: self.audience.clone(),
                user,
                agent_id: scope.agent,
                agent_session_id: scope.agent_session,
                routine_id: scope.routine,
                ttl_secs,
            },
            now,
        )?;
        Ok(connector_token::mint(&self.signer, &claims).await?)
    }
}
