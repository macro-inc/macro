//! The daemon's half of device-code pairing: ask for a code, tell the user
//! where to approve it, poll until the credential is released.
//!
//! [`PairingClient`] speaks the HTTP protocol without printing anything; the
//! control panel drives it frame by frame.

use pairing_id::PairingId;
use reqwest::StatusCode;
use rootcause::prelude::ResultExt as _;
use {
    harnesses_core::models::ClaimPairingRequest, harnesses_core::models::ClaimedPairing,
    harnesses_core::models::CreatePairingRequest, harnesses_core::models::CreatedPairing,
};

use crate::config::{Config, HarnessCredentials};

/// One claim poll's answer.
#[derive(Debug)]
pub enum ClaimStatus {
    /// Not approved yet; poll again.
    Pending,
    /// Approved: the minted credential, released exactly once.
    Claimed(HarnessCredentials),
    /// The pairing can no longer be claimed (expired or already used).
    Gone(String),
    /// The service could not answer this poll (unreachable, or a 5xx or 429
    /// while it deploys or sheds load). The pairing may still be approved:
    /// poll again, more slowly.
    Unavailable(String),
}

/// The pairing protocol against one deployment, print-free.
pub struct PairingClient {
    http: reqwest::Client,
    base: String,
    trace_parent: Option<String>,
}

impl PairingClient {
    /// A client for the deployment the config names.
    pub fn new(config: &Config) -> Self {
        Self::for_macro_api(&config.macro_api)
    }

    /// A client for a deployment described directly by [`crate::config::MacroApi`],
    /// usable before a `macrod.toml` file exists on disk.
    pub fn for_macro_api(macro_api: &crate::config::MacroApi) -> Self {
        Self {
            http: reqwest::Client::new(),
            base: macro_api.storage_url.trim_end_matches('/').to_owned(),
            trace_parent: None,
        }
    }

    /// Claim inside a Macro computer's setup trace.
    pub fn with_trace_parent(mut self, trace_parent: Option<String>) -> Self {
        self.trace_parent = trace_parent;
        self
    }

    /// Open a pairing that requests `name` (see
    /// [`crate::profiles::ConfigSelection::pairing_name`]). Ownership,
    /// permission bypass, and the final name are the approving user's choice
    /// on the web.
    pub async fn start(&self, name: String) -> rootcause::Result<CreatedPairing> {
        let response = self
            .http
            .post(format!("{}/harness-pairings", self.base))
            .json(&CreatePairingRequest {
                name,
                host: Some(host_info()),
            })
            .send()
            .await
            .context("could not reach the service to start pairing")?;
        if !response.status().is_success() {
            let status = response.status();
            let message = response.text().await.unwrap_or_default();
            rootcause::bail!("the service refused to start pairing ({status}): {message}");
        }
        Ok(response
            .json()
            .await
            .context("could not read the pairing the service created")?)
    }

    /// Poll the claim once.
    pub async fn claim(
        &self,
        pairing_id: PairingId,
        device_secret: &str,
    ) -> rootcause::Result<ClaimStatus> {
        let sent = self
            .http
            .post(format!("{}/harness-pairings/{pairing_id}/claim", self.base))
            .headers(crate::telemetry::trace_headers(
                self.trace_parent.as_deref(),
            ))
            .json(&ClaimPairingRequest {
                device_secret: device_secret.to_owned(),
            })
            .send()
            .await;
        let response = match sent {
            Ok(response) => response,
            Err(error) => {
                return Ok(ClaimStatus::Unavailable(format!(
                    "could not reach the service to poll the pairing: {error}"
                )));
            }
        };
        match response.status() {
            StatusCode::ACCEPTED => Ok(ClaimStatus::Pending),
            StatusCode::OK => {
                let claimed: ClaimedPairing = response
                    .json()
                    .await
                    .context("could not read the claimed credential")?;
                Ok(ClaimStatus::Claimed(credentials_from(claimed)))
            }
            StatusCode::GONE => Ok(ClaimStatus::Gone(
                "the pairing is no longer claimable (expired or already used)".to_owned(),
            )),
            status if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS => {
                Ok(ClaimStatus::Unavailable(format!(
                    "the service could not answer the pairing poll ({status})"
                )))
            }
            status => {
                let message = response.text().await.unwrap_or_default();
                rootcause::bail!("the service refused the pairing poll ({status}): {message}");
            }
        }
    }
}

fn credentials_from(claimed: ClaimedPairing) -> HarnessCredentials {
    HarnessCredentials {
        harness_id: claimed.harness.id,
        token: claimed.token,
        pairing_id: None,
    }
}

/// This machine's hostname, or `macrod` when it has none: what a pairing's
/// requested name starts with.
pub fn machine_name() -> String {
    local_hostname().unwrap_or_else(|| "macrod".to_owned())
}

fn local_hostname() -> Option<String> {
    std::process::Command::new("hostname")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .filter(|name| !name.is_empty())
}

fn host_info() -> String {
    let host = local_hostname().unwrap_or_else(|| "unknown-host".to_owned());
    format!("{host} / {}", std::env::consts::OS)
}
