//! HighLevel's tokens as the tools read them: whose a token is, and which
//! sub-account a call goes to.
//!
//! HighLevel's access tokens are JWTs for one agency (a Company token) or one
//! sub-account (a Location token). Location-scoped endpoints take only a
//! Location token, so a Company token is traded for one per sub-account.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::Value;

/// Whose token a HighLevel access token is, from its JWT payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenClass {
    /// A sub-account user's consent: good for that sub-account only.
    Location { location_id: String },
    /// An agency user's consent, through Marketplace app `app_id`.
    Company { company_id: String, app_id: String },
}

/// Reads a token's class from its payload. The signature isn't checked:
/// HighLevel checks it, and the class only picks which calls to make.
pub fn token_class(token: &str) -> Result<TokenClass, String> {
    let mut parts = token.split('.');
    let (Some(_), Some(payload), Some(_), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err("not a JWT".to_owned());
    };
    let bytes = URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .map_err(|_| "payload is not base64url".to_owned())?;
    let claims: Value =
        serde_json::from_slice(&bytes).map_err(|_| "payload is not JSON".to_owned())?;
    let text = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let id = text(&claims["authClassId"]).ok_or("no authClassId")?;
    match claims["authClass"].as_str() {
        Some("Location") => Ok(TokenClass::Location { location_id: id }),
        Some("Company") => Ok(TokenClass::Company {
            company_id: id,
            app_id: text(&claims["oauthMeta"]["client"]).ok_or("no oauthMeta.client")?,
        }),
        other => Err(format!("authClass {other:?}")),
    }
}

/// Which token a location-scoped call goes out with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    /// The connection's own Location token, for its sub-account.
    Own(String),
    /// A Location token minted from the connection's Company token.
    MintFor(String),
}

impl Resolved {
    pub fn location_id(&self) -> &str {
        match self {
            Self::Own(id) | Self::MintFor(id) => id,
        }
    }
}

/// The sub-account a call is for, given the one asked for.
pub fn resolve_location(class: &TokenClass, requested: Option<&str>) -> Result<Resolved, String> {
    let requested = requested.map(str::trim).filter(|id| !id.is_empty());
    match (class, requested) {
        (TokenClass::Location { location_id }, None) => Ok(Resolved::Own(location_id.clone())),
        (TokenClass::Location { location_id }, Some(id)) if id == location_id => {
            Ok(Resolved::Own(location_id.clone()))
        }
        (TokenClass::Location { location_id }, Some(_)) => Err(format!(
            "This connection is for sub-account {location_id} only"
        )),
        (TokenClass::Company { .. }, Some(id)) => Ok(Resolved::MintFor(id.to_owned())),
        (TokenClass::Company { .. }, None) => Err(
            "location_id is required: this connection is an agency's; call list_locations"
                .to_owned(),
        ),
    }
}

#[cfg(test)]
mod test;
