//! `connector client …`: a mock Macro. A thin user of the service's private
//! API through `connector_client`, the same client Macro uses, so whatever
//! works here works for any outside integrator.
//!
//! The bearer, in order: `--token`, `CONNECTOR_TOKEN`, else a fresh token
//! per call minted from `--key` for `--user` (`ENVIRONMENT=local` only; see
//! `token`). The base URL: `--url`, `CONNECTOR_URL`, else
//! [`DEFAULT_URL`] (the service's default `PORT`).
//!
//! - `providers`, `connections`, `disconnect <conn>`: one call each, the
//!   answer printed as JSON.
//! - `connect <provider|mcp-url>`: [`connect`]; with `--no-listen` it only
//!   starts the flow, and `confirm <session> <code>` finishes it
//!   (`session <id>` reads how one ended).
//! - `call <conn> <METHOD> <path>`: one proxied request; the status and
//!   headers on stderr, the body streamed to stdout.
//! - `mcp <conn> tools|call`: [`mcp`].
//! - `check`: [`check`], the operator's live check.
//!
//! There is no refresh command: the service has no refresh route. A call
//! refreshes a token due within `REFRESH_EARLY_SECS`, and the scheduler
//! refreshes those due within `REFRESH_HORIZON_SECS`; to force one locally,
//! set the row's `expires_at` in the past and make a call (README).

mod check;
mod connect;
mod mcp;

#[cfg(test)]
mod test;

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use clap::{Args, Subcommand};
use connector_client::{BearerTokens, ConnectorClient, StaticToken};
use connector_core::model::{Caller, ConnectionId, Error, MacroUserId, Secret};
use connector_core::ports::inbound::{Connections, Proxy};
use http_body_util::BodyExt;
use macro_env_var::maybe_env_vars;
use rootcause::{Report, report};
use url::Url;

use connector_token::MAX_LIFETIME_SECS;

use crate::token::{DEFAULT_KID, LocalMinter, Scope, parse_user};

/// Where the private API listens unless told otherwise: the service's
/// default `PORT`.
pub(crate) const DEFAULT_URL: &str = "http://localhost:8080";

/// Who a call names when the token alone decides the user (`--token`
/// without `--user`): never sent, the service takes the user from the token.
const TOKEN_HOLDER: &str = "macro|token-holder@example.com";

maybe_env_vars! {
    /// The private API's base URL; `--url` wins.
    struct ConnectorUrl;
    /// A bearer token to send as is; `--token` wins.
    struct ConnectorToken;
}

/// `connector client`.
#[derive(Args, Debug)]
pub(crate) struct ClientArgs {
    #[command(flatten)]
    conn: ConnArgs,
    #[command(subcommand)]
    command: ClientCommand,
}

/// How to reach the service and as whom.
#[derive(Args, Debug)]
struct ConnArgs {
    /// The private API's base URL (default `CONNECTOR_URL`, else
    /// http://localhost:8080).
    #[arg(long, global = true)]
    url: Option<Url>,
    /// A bearer token to send as is (default `CONNECTOR_TOKEN`).
    #[arg(long, global = true)]
    token: Option<String>,
    /// Mint a token per call with this private key (`keygen`'s PEM).
    /// `ENVIRONMENT=local` only; needs `--user`.
    #[arg(long, global = true)]
    key: Option<PathBuf>,
    /// The key's ID.
    #[arg(long, global = true, default_value = DEFAULT_KID)]
    kid: String,
    /// The Macro user (`macro|<email>`) the calls act for.
    #[arg(long, global = true)]
    user: Option<String>,
    /// `iss` of minted tokens; default `CONNECTOR_TOKEN_ISSUER`.
    #[arg(long, global = true)]
    issuer: Option<String>,
    /// `aud` of minted tokens; default `CONNECTOR_TOKEN_AUDIENCE`.
    #[arg(long, global = true)]
    audience: Option<String>,
}

#[derive(Subcommand, Debug)]
enum ClientCommand {
    /// List the catalog's providers.
    Providers,
    /// Connect an app: start a flow, open the hosted page, wait for the
    /// browser to land back here, confirm, print the connection.
    Connect(connect::ConnectArgs),
    /// Finish a flow started with `connect --no-listen`.
    Confirm(connect::ConfirmArgs),
    /// How a flow ended.
    Session {
        /// The session's ID.
        id: String,
    },
    /// List the user's connections.
    Connections,
    /// Send one request through a connection's proxy.
    Call(CallArgs),
    /// Talk MCP to a connection of an MCP provider.
    Mcp(mcp::McpArgs),
    /// Disconnect: revoke upstream where possible, delete the credential.
    Disconnect {
        /// The connection's ID.
        conn: String,
    },
    /// Check every connection of the user (or `--app`'s) end to end.
    Check(check::CheckArgs),
}

/// `call <conn> <METHOD> <path>`.
#[derive(Args, Debug)]
struct CallArgs {
    /// The connection's ID.
    conn: String,
    /// The HTTP method.
    method: http::Method,
    /// The path and query under the provider's base URL (`/` is an MCP
    /// provider's endpoint), sent as given.
    path: String,
    /// The request body.
    #[arg(long, conflicts_with = "body_file")]
    body: Option<String>,
    /// The request body, from a file.
    #[arg(long)]
    body_file: Option<PathBuf>,
    /// A request header: `-H <name> <value>` (repeat).
    #[arg(short = 'H', long = "header", num_args = 2, value_names = ["NAME", "VALUE"])]
    headers: Vec<String>,
    /// Send the path under this base instead (`https://host[/base]`); the
    /// service allows only the provider's `allowed_hosts`.
    #[arg(long)]
    base_url_override: Option<Url>,
}

/// The client and the user its calls act for.
pub(crate) struct Session {
    pub(crate) client: ConnectorClient,
    pub(crate) user: MacroUserId,
    /// `--user` as given, for reports.
    pub(crate) user_label: Option<String>,
    tokens: Arc<dyn BearerTokens>,
}

impl Session {
    /// A bearer for the user, for a transport outside `ConnectorClient` (MCP).
    pub(crate) async fn bearer(&self) -> Result<Secret, Report> {
        self.tokens
            .token(&Caller::user(self.user.clone()))
            .await
            .map_err(service)
    }
}

pub(crate) async fn run(args: ClientArgs) -> Result<(), Report> {
    let session = session(args.conn)?;
    match args.command {
        ClientCommand::Providers => print_json(
            &session
                .client
                .providers_as(&session.user)
                .await
                .map_err(service)?,
        ),
        ClientCommand::Connections => {
            print_json(&session.client.list(&session.user).await.map_err(service)?)
        }
        ClientCommand::Disconnect { conn } => {
            let revoke = session
                .client
                .disconnect(&session.user, &ConnectionId(conn))
                .await
                .map_err(service)?;
            println!("disconnected (revoke: {})", revoke.as_str());
            Ok(())
        }
        ClientCommand::Connect(args) => connect::run(&session, args).await,
        ClientCommand::Confirm(args) => connect::confirm(&session, args).await,
        ClientCommand::Session { id } => connect::outcome(&session, id).await,
        ClientCommand::Call(args) => call(&session, args).await,
        ClientCommand::Mcp(args) => mcp::run(&session, args).await,
        ClientCommand::Check(args) => check::run(&session, args).await,
    }
}

/// The client and user from the flags and environment.
fn session(args: ConnArgs) -> Result<Session, Report> {
    let base = match args.url {
        Some(url) => url,
        None => {
            let url = ConnectorUrl::new()
                .map(|v| v.as_ref().to_owned())
                .unwrap_or_else(|| DEFAULT_URL.to_owned());
            Url::parse(&url).map_err(|_| report!("CONNECTOR_URL is not a URL"))?
        }
    };
    let user = args.user.as_deref().map(parse_user).transpose()?;
    let token = args
        .token
        .or_else(|| ConnectorToken::new().map(|v| v.as_ref().to_owned()));
    let tokens: Arc<dyn BearerTokens> = match (token, &args.key, &user) {
        (Some(token), _, _) => Arc::new(StaticToken(Secret(token))),
        (None, Some(key), Some(_)) => Arc::new(Minted(LocalMinter::load(
            key,
            args.kid,
            args.issuer,
            args.audience,
        )?)),
        (None, Some(_), None) => return Err(report!("--key mints for --user: pass --user")),
        (None, None, _) => {
            return Err(report!(
                "no bearer: pass --token, set CONNECTOR_TOKEN, or pass --key and --user"
            ));
        }
    };
    let client = ConnectorClient::new(base, tokens.clone())
        .map_err(|e| report!("the client could not be built: {e}"))?;
    let user = match user {
        Some(user) => user,
        None => parse_user(TOKEN_HOLDER)?,
    };
    Ok(Session {
        client,
        user,
        user_label: args.user,
        tokens,
    })
}

/// A fresh token per call from the local key.
struct Minted(LocalMinter);

#[async_trait]
impl BearerTokens for Minted {
    async fn token(&self, caller: &Caller) -> connector_core::model::Result<Secret> {
        let scope = Scope {
            agent: caller.agent_id,
            agent_session: None,
            routine: caller.routine_id,
        };
        self.0
            .mint(caller.user.clone(), scope, MAX_LIFETIME_SECS)
            .await
            .map(Secret)
            .map_err(|e| Error::Invalid(format!("minting a token failed: {e}")))
    }
}

/// The service's error as a report: its kind, and `Invalid`'s message.
pub(crate) fn service(error: Error) -> Report {
    match error {
        Error::Invalid(message) => report!("invalid: {message}"),
        Error::NeedsReauth(id) => report!("needs_reauth: connection {} must reconnect", id.0),
        Error::MissingScope { needed } => report!(
            "missing_scope: needs {}",
            needed
                .iter()
                .map(|s| s.0.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        ),
        Error::RateLimited { retry_after_secs } => {
            report!("rate_limited: retry after {retry_after_secs} s")
        }
        other => report!("{}", connector_client::kind(&other)),
    }
}

fn print_json<T: serde::Serialize>(value: &T) -> Result<(), Report> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

/// `call`: the request through the proxy, the answer's head on stderr and
/// its body streamed to stdout as it arrives.
async fn call(session: &Session, args: CallArgs) -> Result<(), Report> {
    let body = match (&args.body, &args.body_file) {
        (Some(body), _) => Bytes::from(body.clone()),
        (None, Some(file)) => Bytes::from(std::fs::read(file)?),
        (None, None) => Bytes::new(),
    };
    let uri = proxy_uri(&args.path, args.base_url_override.as_ref())?;
    let mut builder = http::Request::builder().method(args.method).uri(uri);
    for pair in args.headers.chunks(2) {
        if let [name, value] = pair {
            builder = builder.header(name, value);
        }
    }
    let request = builder
        .body(body)
        .map_err(|e| report!("not a request: {e}"))?;
    let response = session
        .client
        .call(&session.user, &ConnectionId(args.conn), request)
        .await
        .map_err(service)?;
    let (head, mut body) = response.into_parts();
    eprintln!("{}", head.status);
    for (name, value) in &head.headers {
        eprintln!("{name}: {}", String::from_utf8_lossy(value.as_bytes()));
    }
    let mut out = std::io::stdout().lock();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|e| report!("the body broke: {e}"))?;
        if let Ok(data) = frame.into_data() {
            out.write_all(&data)?;
            out.flush()?;
        }
    }
    Ok(())
}

/// `path` as the proxy's URI: as given, or absolute under `base`.
pub(crate) fn proxy_uri(path: &str, base: Option<&Url>) -> Result<http::Uri, Report> {
    let text = match base {
        None => path.to_owned(),
        Some(base) => format!("{}{path}", base.as_str().trim_end_matches('/')),
    };
    text.parse()
        .map_err(|_| report!("not a path and query (or a URL under --base-url-override)"))
}
