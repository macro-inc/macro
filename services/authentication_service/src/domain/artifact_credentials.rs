//! Issues an artifact page's credential: a short-lived Macro API token for
//! the person using the page that signs the artifact (`artifact_id`) and the
//! scope their level on it gives (`agent_scope`). Every service that accepts
//! the token holds it to that scope, and counts its calls as a program's.
//!
//! The artifact domain checks the person's access to the artifact and picks
//! the scope before it asks; this service, which already holds the signing
//! key, signs only artifact scopes for a few minutes, and only for an internal
//! caller. So the key stays where it is, and the issuing route can mint no
//! more than an internal caller could already do as any user.

use std::{future::Future, time::Duration};

use agent_attribution::scope::ArtifactScope;
use chrono::{DateTime, DurationRound, Utc};
use macro_auth::macro_api_token::{EncodeMacroApiTokenArgs, encode_macro_api_token};
use macro_user_id::user_id::MacroUserIdStr;
use shared_types::authentication::artifact_credential::{MAX_LIFETIME, MIN_LIFETIME};
use uuid::Uuid;

#[cfg(test)]
mod test;

/// One person's credential for one artifact.
#[derive(Debug, Clone)]
pub struct ArtifactCredentialRequest {
    /// The person using the page.
    pub user: MacroUserIdStr<'static>,
    /// The artifact's document id.
    pub artifact_id: Uuid,
    /// The scope the person's level on the artifact gives.
    pub scope: ArtifactScope,
    /// How long it lives, from [`MIN_LIFETIME`] to [`MAX_LIFETIME`].
    pub lifetime: Duration,
}

/// The signed credential and when it lapses.
pub struct IssuedArtifactCredential {
    /// The Macro API token.
    pub token: String,
    /// No later than the token's own expiry.
    pub expires_at: DateTime<Utc>,
}

/// The person as a token's claims name them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenSubject {
    /// Their FusionAuth root id.
    pub fusion_user_id: String,
    /// Their Macro user id (`macro|…`).
    pub macro_user_id: String,
    /// Their organization, if any.
    pub organization_id: Option<i32>,
}

/// Looks up the person a token is for.
pub trait TokenSubjects: Send + Sync {
    /// The person, or `None` when there is no such user.
    fn subject(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<TokenSubject>, rootcause::Report>> + Send;
}

/// Why a credential was not issued.
#[derive(Debug, thiserror::Error)]
pub enum ArtifactCredentialError {
    /// The lifetime is outside [`MIN_LIFETIME`]..=[`MAX_LIFETIME`].
    #[error("an artifact credential lives from 1 to 15 minutes")]
    InvalidLifetime,
    /// No user has that id.
    #[error("no such user")]
    UnknownUser,
    /// The lookup or the signature failed.
    #[error("could not issue an artifact credential")]
    Internal(rootcause::Report),
}

/// Signs artifact credentials with the Macro API token key.
pub struct ArtifactCredentialIssuer<S> {
    subjects: S,
    issuer: String,
    private_key: String,
}

impl<S: TokenSubjects> ArtifactCredentialIssuer<S> {
    /// An issuer over `subjects`, signing as `issuer` with `private_key`.
    pub fn new(subjects: S, issuer: String, private_key: String) -> Self {
        Self {
            subjects,
            issuer,
            private_key,
        }
    }

    /// Sign a credential for `request`'s person and artifact, held to its
    /// scope.
    #[tracing::instrument(
        name = "artifact.credential.issue",
        skip_all,
        err,
        fields(
            artifact_id = %request.artifact_id,
            scope = request.scope.session_scope().as_str(),
            lifetime_seconds = request.lifetime.as_secs(),
        )
    )]
    pub async fn issue(
        &self,
        request: ArtifactCredentialRequest,
    ) -> Result<IssuedArtifactCredential, ArtifactCredentialError> {
        if !(MIN_LIFETIME..=MAX_LIFETIME).contains(&request.lifetime) {
            return Err(ArtifactCredentialError::InvalidLifetime);
        }
        let subject = self
            .subjects
            .subject(&request.user)
            .await
            .map_err(ArtifactCredentialError::Internal)?
            .ok_or(ArtifactCredentialError::UnknownUser)?;

        let lifetime_seconds = request.lifetime.as_secs();
        let expiry_seconds = usize::try_from(lifetime_seconds).map_err(|error| {
            ArtifactCredentialError::Internal(rootcause::report!(error).into_dynamic())
        })?;
        let lifetime = chrono::TimeDelta::from_std(Duration::from_secs(lifetime_seconds)).map_err(
            |error| ArtifactCredentialError::Internal(rootcause::report!(error).into_dynamic()),
        )?;
        // Whole seconds read before signing, as the encoder counts `exp`, so
        // it is never later than the token's expiry.
        let expires_at = Utc::now()
            .duration_trunc(chrono::TimeDelta::seconds(1))
            .map_err(|error| {
                ArtifactCredentialError::Internal(rootcause::report!(error).into_dynamic())
            })?
            + lifetime;
        let token = encode_macro_api_token(EncodeMacroApiTokenArgs {
            fusionauth_id: subject.fusion_user_id,
            macro_user_id: subject.macro_user_id,
            organization_id: subject.organization_id,
            issuer: self.issuer.clone(),
            private_key: self.private_key.clone(),
            expiry_seconds,
            // A page is no agent, routine or code-mode run: its own claim
            // and scope say what it is.
            agent_id: None,
            agent_via: None,
            agent_correlation_id: None,
            agent_session_id: None,
            routine_id: None,
            routine_run: None,
            agent_scope: Some(request.scope.session_scope().as_str().to_owned()),
            artifact_id: Some(request.artifact_id),
            // A page is never part of a routine run's chain.
            routine_cascade: None,
        })
        .map_err(|error| ArtifactCredentialError::Internal(rootcause::report!("{error:#}")))?;
        Ok(IssuedArtifactCredential { token, expires_at })
    }
}
