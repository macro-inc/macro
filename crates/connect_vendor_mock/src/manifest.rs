//! The local stack's contract between the mock vendors and Connect.
//!
//! `connect-vendor-mocks` starts one mock per profile and writes a
//! [`Manifest`] as JSON. Connect (`connect_server`) reads it from
//! `CONNECT_VENDOR_MOCKS` and serves only the apps in it, pointed at their
//! mocks. The local stack check (`connect_integration --mock-stack`) reads it
//! to drive each mock through its [control API](CONTROL_PREFIX).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Fault;

/// Every mock serves its control API under this path on its own origin. No
/// vendor path starts with it.
///
/// - `POST {control}/consent` with [`ConsentRequest`]: consents as a user
///   would; 200 with [`Redirect`], or 422 with [`ControlError`] when the
///   vendor would show an error page.
/// - `POST {control}/deny` with [`ConsentRequest`] (`grant` ignored): 200 with
///   [`Redirect`] carrying `error=access_denied`.
/// - `POST {control}/advance` with [`Advance`]: moves the mock's clock; 204.
/// - `POST {control}/fault` with [`ArmFault`]: arms a fault; 204.
/// - `GET {control}/recorded`: 200 with [`Recorded`](crate::Recorded).
///
/// A malformed body is a 400 with [`ControlError`].
pub const CONTROL_PREFIX: &str = "/__mock";

/// The client id and secret every mock knows as Connect's own OAuth app at
/// an `own_app` vendor.
pub const OWN_CLIENT_ID: &str = "mock-own-client";
/// The secret of [`OWN_CLIENT_ID`].
pub const OWN_CLIENT_SECRET: &str = "mock-own-secret";

/// The user's own app at a `customer_app` vendor, in the shape Connect's
/// setup page accepts (Slack's: digits, a dot, digits; an alphanumeric
/// secret). Every mock knows it too.
pub const CUSTOMER_CLIENT_ID: &str = "1000000001.2000000002";
/// The secret of [`CUSTOMER_CLIENT_ID`].
pub const CUSTOMER_CLIENT_SECRET: &str = "mockcustomersecret0001";

/// The running fleet, as `connect-vendor-mocks` writes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// By app id.
    pub apps: BTreeMap<String, MockedApp>,
}

/// One running mock, with the URLs Connect's registry entry takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MockedApp {
    /// `http://127.0.0.1:<port>`.
    pub origin: String,
    /// The MCP endpoint, or the API base for an API connector.
    pub mcp_url: String,
    /// The vendor's authorization endpoint, on the mock.
    pub authorization_url: String,
    /// The vendor's token endpoint, on the mock.
    pub token_url: String,
    /// The vendor's revocation endpoint, on the mock (`/revoke` when its
    /// metadata names none).
    pub revocation_url: String,
    /// An API connector: Connect serves its MCP and calls the mock's API at
    /// `origin`.
    pub api_only: bool,
    /// `{origin}{CONTROL_PREFIX}`.
    pub control: String,
    /// The one key the vendor's key-only API takes (the profile's
    /// `api_key`): what the user pastes on Connect's key page. Connect checks
    /// it at the registry's `check_url` path on `origin`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
}

/// The body of `{control}/consent` and `{control}/deny`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsentRequest {
    /// Where Connect sent the user: the mock's authorization URL with its
    /// query.
    pub authorization_url: String,
    /// Narrows the scopes when the profile lets the user; `None` grants what
    /// was asked, and an empty list denies.
    #[serde(default)]
    pub grant: Option<Vec<String>>,
    /// The vendor user who consents; `None` is the mock's one default user.
    #[serde(default)]
    pub user: Option<String>,
}

/// The answer to a consent or a denial: where the vendor sends the user.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Redirect {
    /// Connect's callback with `code` and `state`, or `error`.
    pub redirect: String,
}

/// The body of `{control}/advance`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Advance {
    /// How far the mock's clock moves forward.
    pub seconds: u64,
}

/// The body of `{control}/fault`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArmFault {
    /// The fault to switch on.
    pub fault: Fault,
    /// How many matching requests it applies to; `0` arms nothing.
    pub times: u32,
}

/// A control request the mock refused.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlError {
    /// Why, in words.
    pub error: String,
}
