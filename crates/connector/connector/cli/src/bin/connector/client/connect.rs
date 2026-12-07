//! `connect <provider|mcp-url>`: plays Macro's web app for one flow.
//!
//! `POST /connect/{provider}` (or `POST /connect` for an MCP server by URL)
//! with `--callback` as the flow's callback, prints the hosted page's URL
//! (and opens it with `--open`), then listens on `--callback` as Macro's
//! callback would. The finished flow lands there with `session` and a
//! one-time `confirm` code; this confirms it (`POST
//! /sessions/{id}/confirm`) and prints the connection. A flow that failed
//! or expired lands without a code: the session's outcome says why.
//!
//! The service sends a flow only to its app origin (`AppServiceUrl`), so
//! start it with that origin set to the listener's: `run.sh --app-origin
//! http://127.0.0.1:18090` (`OVERRIDE_APP_SERVICE_URL`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::Router;
use axum::extract::{Query, State};
use axum::routing::get;
use clap::Args;
use connector_core::conventions::CONFIRM_PARAM;
use connector_core::model::{
    ConnectOptions, ConnectTarget, ProviderId, Scope, SessionId, SessionOutcome,
};
use connector_core::ports::inbound::Connect;
use connector_core::service::SESSION_PARAM;
use rootcause::{Report, report};
use tokio::sync::oneshot;
use url::Url;

use super::{Session, print_json, service};

/// Where the flow lands unless told otherwise: a loopback port of its own.
pub(crate) const DEFAULT_CALLBACK: &str = "http://127.0.0.1:18090/connected";

/// What the browser is shown once it lands.
const LANDED: &str = "Landed. The connector CLI has the result; you can close this tab.";

/// `connect`.
#[derive(Args, Debug)]
pub(crate) struct ConnectArgs {
    /// A catalog provider's ID (`connector client providers`), or an MCP
    /// server's URL.
    target: String,
    /// A scope to ask for beyond the provider's defaults (repeat).
    #[arg(long = "scope")]
    scopes: Vec<String>,
    /// Open the hosted page in the default browser.
    #[arg(long)]
    open: bool,
    /// Macro's callback for this flow: the command listens on its host and
    /// port. Its origin must be the service's app origin.
    #[arg(long, default_value = DEFAULT_CALLBACK)]
    callback: Url,
    /// Seconds to wait for the browser to land.
    #[arg(long, default_value_t = 600)]
    wait_secs: u64,
    /// Start the flow and print its session and hosted page as JSON, without
    /// listening: whatever serves `--callback` receives the landing, and
    /// `confirm` finishes it. For several flows at once on one callback.
    #[arg(long)]
    no_listen: bool,
}

/// `confirm <session> <code>`: finishes a flow started with `connect
/// --no-listen`, with the `session` and `confirm` its landing carried.
#[derive(Args, Debug)]
pub(crate) struct ConfirmArgs {
    /// The session ID the landing carried.
    session: String,
    /// The one-time `confirm` code the landing carried (it may start with
    /// `-`).
    #[arg(allow_hyphen_values = true)]
    code: String,
}

pub(crate) async fn confirm(session: &Session, args: ConfirmArgs) -> Result<(), Report> {
    let connection = session
        .client
        .confirm(&session.user, &SessionId(args.session), &args.code)
        .await
        .map_err(service)?;
    print_json(&connection)
}

/// `session <id>`: how a flow ended.
pub(crate) async fn outcome(session: &Session, id: String) -> Result<(), Report> {
    print_json(
        &session
            .client
            .session(&session.user, &SessionId(id))
            .await
            .map_err(service)?,
    )
}

/// `--no-listen`: begin, print the session and page, return.
async fn begin_only(session: &Session, args: ConnectArgs) -> Result<(), Report> {
    let opts = ConnectOptions {
        scopes: args.scopes.into_iter().map(Scope).collect(),
        callback_url: args.callback,
    };
    let flow = session
        .client
        .begin(&session.user, target(&args.target), opts)
        .await
        .map_err(service)?;
    print_json(&flow)
}

/// What the landing told us.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Landing {
    /// The flow finished: confirm with this code.
    Confirm(String),
    /// The flow ended without a code (declined, failed, expired).
    Ended,
}

/// Reads Macro's callback query for `session`.
pub(crate) fn landing(
    query: &BTreeMap<String, String>,
    session: &SessionId,
) -> Result<Landing, Report> {
    match query.get(SESSION_PARAM) {
        Some(landed) if landed == &session.0 => {}
        Some(_) => return Err(report!("a different session landed on the callback")),
        None => return Err(report!("the callback came without a session")),
    }
    Ok(match query.get(CONFIRM_PARAM) {
        Some(code) if !code.is_empty() => Landing::Confirm(code.clone()),
        _ => Landing::Ended,
    })
}

/// What `connect` asks the service to connect.
pub(crate) fn target(text: &str) -> ConnectTarget {
    match Url::parse(text) {
        Ok(url) if matches!(url.scheme(), "https" | "http") => ConnectTarget::McpServer(url),
        _ => ConnectTarget::Provider(ProviderId(text.to_owned())),
    }
}

type Landed = Arc<Mutex<Option<oneshot::Sender<BTreeMap<String, String>>>>>;

pub(crate) async fn run(session: &Session, args: ConnectArgs) -> Result<(), Report> {
    if args.no_listen {
        return begin_only(session, args).await;
    }
    let host = args
        .callback
        .host_str()
        .ok_or_else(|| report!("--callback has no host"))?
        .to_owned();
    let port = args
        .callback
        .port_or_known_default()
        .ok_or_else(|| report!("--callback has no port"))?;
    let listener = tokio::net::TcpListener::bind((host.as_str(), port))
        .await
        .map_err(|e| report!("can't listen on {host}:{port} for the callback: {e}"))?;

    let (tx, rx) = oneshot::channel();
    let landed: Landed = Arc::new(Mutex::new(Some(tx)));
    let router = Router::new()
        .route(args.callback.path(), get(land))
        .with_state(landed);
    let (stop, stopped) = oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
    });

    let opts = ConnectOptions {
        scopes: args.scopes.into_iter().map(Scope).collect(),
        callback_url: args.callback.clone(),
    };
    let flow = session
        .client
        .begin(&session.user, target(&args.target), opts)
        .await
        .map_err(service)?;
    eprintln!("open the hosted page: {}", flow.url);
    eprintln!("waiting for the browser to land on {}", args.callback);
    if args.open
        && let Err(e) = webbrowser::open(flow.url.as_str())
    {
        eprintln!("could not open a browser ({e}); open the page by hand");
    }

    let query = tokio::time::timeout(Duration::from_secs(args.wait_secs), rx).await;
    let _ = stop.send(());
    let _ = server.await;
    let query = query
        .map_err(|_| report!("no browser landed within {} s", args.wait_secs))?
        .map_err(|_| report!("the callback listener stopped"))?;

    match landing(&query, &flow.id)? {
        Landing::Confirm(code) => {
            let connection = session
                .client
                .confirm(&session.user, &flow.id, &code)
                .await
                .map_err(service)?;
            print_json(&connection)
        }
        Landing::Ended => match session
            .client
            .session(&session.user, &flow.id)
            .await
            .map_err(service)?
        {
            SessionOutcome::Failed { reason } => Err(report!("the flow failed: {reason}")),
            SessionOutcome::Expired => Err(report!("the flow expired")),
            SessionOutcome::Pending => Err(report!("the flow landed without a code")),
            SessionOutcome::Connected(connection) => print_json(&connection),
        },
    }
}

/// The callback route: hands the query to `run`, once.
async fn land(
    State(landed): State<Landed>,
    Query(query): Query<BTreeMap<String, String>>,
) -> &'static str {
    if let Some(tx) = landed.lock().unwrap_or_else(PoisonError::into_inner).take() {
        let _ = tx.send(query);
    }
    LANDED
}
