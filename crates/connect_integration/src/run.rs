//! Picks the mode from the command line and runs it.

use std::process::ExitCode;

use url::Url;
use zeroize::Zeroizing;

use crate::{Args, checks, live::run_live, load, mock_stack};

/// Runs the mode `args` names and returns the process's exit code. Reports go
/// to stdout, usage errors to stderr.
pub fn run(args: Args) -> impl Future<Output = ExitCode> {
    run_args(args)
}

async fn run_args(args: Args) -> ExitCode {
    #[expect(
        clippy::disallowed_methods,
        reason = "an opt-in test binary, not the service: it has no config loader"
    )]
    let environment_key = std::env::var("CONNECT_IT_CUSTOMER_KEY").ok();
    let Some(customer_key) = customer_key(environment_key).map(Zeroizing::new) else {
        eprintln!("CONNECT_IT_CUSTOMER_KEY is required");
        return ExitCode::FAILURE;
    };
    let base = args.base_url;
    if args.live {
        // clap requires --user with --live.
        let user = args.user.unwrap_or_default();
        return run_live(base, customer_key, user, args.app, args.json).await;
    }
    if args.load {
        return load::run(load::Config {
            base,
            key: customer_key,
            user: args.user.unwrap_or_default(),
            apps: args.app,
            rps: args.rps.unwrap_or_default(),
            duration_secs: args.duration_secs.unwrap_or_default(),
            json: args.json,
            allow_vendor_mcp: args.allow_vendor_mcp,
        })
        .await;
    }
    if args.mock_stack {
        let Some(redirect_origin) = args.redirect_origin else {
            eprintln!("--redirect-origin is required");
            return ExitCode::FAILURE;
        };
        if !is_origin(&base) || !is_origin(&redirect_origin) {
            eprintln!("base URL and redirect origin must be HTTP(S) origins");
            return ExitCode::FAILURE;
        }
        // clap requires --manifest with --mock-stack.
        return mock_stack::run(
            base,
            redirect_origin,
            args.manifest.unwrap_or_default(),
            customer_key,
            args.app,
            args.json,
        )
        .await;
    }
    if !args.app.is_empty() || args.json {
        eprintln!("--app and --json require --live or --mock-stack");
        return ExitCode::FAILURE;
    }
    let public_url = args.public_url.unwrap_or_else(|| base.clone());
    let Some(redirect_origin) = args.redirect_origin else {
        eprintln!("--redirect-origin is required");
        return ExitCode::FAILURE;
    };
    if !is_origin(&base) || !is_origin(&public_url) || !is_origin(&redirect_origin) {
        eprintln!("base URL, public URL, and redirect origin must be HTTP(S) origins");
        return ExitCode::FAILURE;
    }
    if args.follow_vendor && !args.acceptance && base.scheme() != "https" {
        eprintln!("--follow-vendor requires a public HTTPS base URL");
        return ExitCode::FAILURE;
    }
    checks::run(checks::Config {
        base,
        public_url,
        redirect_origin,
        customer_key,
        follow_vendor: args.follow_vendor,
        acceptance: args.acceptance,
        dcr_only: args.dcr_only,
    })
    .await
}

/// The customer key, from `CONNECT_IT_CUSTOMER_KEY` only: a command line is
/// readable by every process on the machine, so there is no flag for it.
pub(crate) fn customer_key(environment: Option<String>) -> Option<String> {
    environment.filter(|key| !key.is_empty())
}

/// Whether `url` is a bare HTTP(S) origin: no path, query or fragment.
pub(crate) fn is_origin(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
}
