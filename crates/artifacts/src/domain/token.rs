//! The content token: what lets one viewer load one version's files from the
//! artifact's origin for a few minutes.
//!
//! The token rides in the page URL's path, so every relative URL in the page
//! carries it without the author knowing, and no cookie is needed in a
//! third-party frame. The page can read its own URL, so the token names the
//! viewer only by a keyed hash: the page's author learns nothing about who is
//! looking. It names one artifact and one version and is refused for any
//! other. It lives minutes, and the frame renews it through the normal access
//! check, so a person removed from the artifact loses its files within one
//! lifetime.

#[cfg(test)]
mod test;

use base64::Engine;
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::domain::error::ArtifactError;
use crate::domain::models::VersionNumber;

/// How long a content token lasts.
pub const TOKEN_LIFETIME: chrono::Duration = chrono::Duration::minutes(5);

/// Only the content router accepts this audience, and it accepts nothing
/// else: no document permission token decoder accepts a token that names an
/// audience, and this decoder requires it.
const AUDIENCE: &str = "artifact-content";
const ISSUER: &str = "artifacts";

/// Who is looking, as the token names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Viewer {
    /// A signed-in person.
    Person(MacroUserIdStr<'static>),
    /// Whoever arrived by a public link, signed in or not, or an owner
    /// viewing the page as such a visitor will. The token names nobody and
    /// opens the current version alone, like every token; nothing it lets
    /// load acts as anyone.
    Visitor,
}

/// What a visitor's token names in place of a person.
const VISITOR: &str = "visitor";

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    aud: String,
    iss: String,
    /// The artifact document.
    doc: String,
    /// The one version it opens.
    ver: VersionNumber,
    /// A keyed hash of the viewer.
    vwr: String,
    iat: i64,
    exp: i64,
}

/// A token as issued, with when it stops working.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedToken {
    /// The signed token.
    pub token: String,
    /// When it expires.
    pub expires_at: DateTime<Utc>,
}

/// What a verified token allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentGrant {
    /// The version it opens.
    pub version: VersionNumber,
    /// The keyed hash of the viewer, for traces and rate limits.
    pub viewer: String,
}

/// Signs and verifies content tokens with one secret.
#[derive(Clone)]
pub struct ContentTokens {
    secret: Vec<u8>,
}

impl std::fmt::Debug for ContentTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContentTokens").finish_non_exhaustive()
    }
}

impl ContentTokens {
    /// Tokens signed with `secret` (HS256).
    pub fn new(secret: impl Into<Vec<u8>>) -> Self {
        Self {
            secret: secret.into(),
        }
    }

    fn viewer_hash(&self, viewer: &Viewer) -> Result<String, ArtifactError> {
        let user_id = match viewer {
            Viewer::Person(user_id) => user_id,
            Viewer::Visitor => return Ok(VISITOR.to_owned()),
        };
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.secret)
            .map_err(|error| ArtifactError::Internal(error.into()))?;
        mac.update(b"artifact-viewer:");
        mac.update(user_id.as_ref().as_bytes());
        let digest = mac.finalize().into_bytes();
        Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&digest[..16]))
    }

    /// A token for `viewer` to load version `version` of `document_id`.
    pub fn issue(
        &self,
        document_id: &str,
        version: VersionNumber,
        viewer: &Viewer,
        now: DateTime<Utc>,
    ) -> Result<IssuedToken, ArtifactError> {
        let expires_at = now + TOKEN_LIFETIME;
        let claims = Claims {
            aud: AUDIENCE.to_owned(),
            iss: ISSUER.to_owned(),
            doc: document_id.to_owned(),
            ver: version,
            vwr: self.viewer_hash(viewer)?,
            iat: now.timestamp(),
            exp: expires_at.timestamp(),
        };
        let token = jsonwebtoken::encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(&self.secret),
        )
        .map_err(|error| ArtifactError::Internal(error.into()))?;
        Ok(IssuedToken { token, expires_at })
    }

    /// The grant in a visitor's `token` for `document_id`: a token the public
    /// link (or the owner's "View as visitor") issued, unexpired. A person's
    /// token is refused, so a visitor's claim is never a person's.
    pub fn verify_visitor(
        &self,
        token: &str,
        document_id: &str,
        now: DateTime<Utc>,
    ) -> Result<ContentGrant, ArtifactError> {
        let grant = self.verify(token, document_id, now)?;
        if grant.viewer != VISITOR {
            return Err(ArtifactError::InvalidToken);
        }
        Ok(grant)
    }

    /// The grant in `token` when it is signed, unexpired and for
    /// `document_id`, the artifact whose origin the request reached.
    pub fn verify(
        &self,
        token: &str,
        document_id: &str,
        now: DateTime<Utc>,
    ) -> Result<ContentGrant, ArtifactError> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.set_audience(&[AUDIENCE]);
        validation.set_issuer(&[ISSUER]);
        validation.set_required_spec_claims(&["exp", "aud", "iss"]);
        // Expiry is checked below against `now`, so tests and the service
        // agree on one clock.
        validation.validate_exp = false;
        validation.leeway = 0;

        let claims = jsonwebtoken::decode::<Claims>(
            token,
            &DecodingKey::from_secret(&self.secret),
            &validation,
        )
        .map_err(|_| ArtifactError::InvalidToken)?
        .claims;

        if claims.exp <= now.timestamp() || claims.doc != document_id {
            return Err(ArtifactError::InvalidToken);
        }
        Ok(ContentGrant {
            version: claims.ver,
            viewer: claims.vwr,
        })
    }
}
