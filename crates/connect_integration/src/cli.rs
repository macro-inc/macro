//! The runner's command line.

use std::path::PathBuf;

use clap::Parser;
use url::Url;

/// Opt-in checks against a running Connect. With no mode flag, the default
/// checks run against `--base-url`.
#[derive(Parser)]
pub struct Args {
    /// Connect's origin, where the runner calls its API.
    #[arg(long)]
    pub(crate) base_url: Url,
    /// The origin Connect's links must point at, when it differs from
    /// `--base-url`.
    #[arg(long)]
    pub(crate) public_url: Option<Url>,
    /// An origin the customer key allows; sessions return to
    /// `connect-integration/callback` on it.
    #[arg(long, required_unless_present_any = ["live", "load"])]
    pub(crate) redirect_origin: Option<Url>,
    /// Follow each authorization redirect to the vendor and fail on an OAuth
    /// error there.
    #[arg(long)]
    pub(crate) follow_vendor: bool,
    /// Check every live app's authorization page instead of the default
    /// checks.
    #[arg(long)]
    pub(crate) acceptance: bool,
    /// With `--acceptance`, only the apps that register by DCR.
    #[arg(long, requires = "acceptance")]
    pub(crate) dcr_only: bool,
    /// Read real data through Connect for `--user`'s real connections.
    #[arg(
        long,
        requires = "user",
        conflicts_with_all = ["acceptance", "follow_vendor", "mock_stack", "load"]
    )]
    pub(crate) live: bool,
    /// Send fixed-rate MCP gateway traffic for one user's connections.
    #[arg(
        long,
        requires_all = ["user", "app", "rps", "duration_secs"],
        conflicts_with_all = ["live", "acceptance", "follow_vendor", "mock_stack"]
    )]
    pub(crate) load: bool,
    /// Exercise a running Connect and mock-vendor stack over HTTP.
    #[arg(long, requires = "manifest", conflicts_with_all = ["acceptance", "follow_vendor"])]
    pub(crate) mock_stack: bool,
    /// Manifest written by `connect-vendor-mocks`.
    #[arg(long, requires = "mock_stack")]
    pub(crate) manifest: Option<PathBuf>,
    /// The external user ID whose connections `--live` or `--load` checks.
    #[arg(long)]
    pub(crate) user: Option<String>,
    /// An app `--live`, `--load`, or `--mock-stack` checks; repeatable.
    #[arg(long)]
    pub(crate) app: Vec<String>,
    /// Requests per second in load mode.
    #[arg(long, requires = "load")]
    pub(crate) rps: Option<f64>,
    /// Seconds to send requests in load mode.
    #[arg(long, requires = "load")]
    pub(crate) duration_secs: Option<u64>,
    /// Permit load against an app backed by a vendor MCP server.
    #[arg(long, requires = "load")]
    pub(crate) allow_vendor_mcp: bool,
    /// Print the `--live`, `--load`, or `--mock-stack` report as JSON.
    #[arg(long)]
    pub(crate) json: bool,
}
