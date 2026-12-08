//! Plan-based model access for the in-memory runtime only.

use agent_api_keys_core::ModelProvider;
use agent_loop::current_model;
use ai_chat_core::models::{CHAT_MODELS, FREE_MODEL};
use async_trait::async_trait;
use model_owner::Owner;
use roles_and_permissions_core::{model::PermissionId, port::UserRolesAndPermissionsService};

/// The model entitlement resolved from the trusted session owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelAccess {
    /// Only the free model is available.
    Free,
    /// Every model supported by the in-memory engine is available.
    Paid,
}

impl ModelAccess {
    /// Whether the plan permits a model; runtime support is checked separately.
    pub fn allows(self, model: &str) -> bool {
        self == Self::Paid || model == FREE_MODEL
    }

    /// Replace a retired or inaccessible persisted/default model when opening
    /// a session: a retired model becomes its replacement first.
    pub fn default_model(self, configured: &str) -> &str {
        let configured = current_model(configured, CHAT_MODELS);
        if self.allows(configured) {
            configured
        } else {
            FREE_MODEL
        }
    }

    /// The supported models this owner may select.
    pub fn models<'a>(self, supported: &[&'a str]) -> Vec<&'a str> {
        supported
            .iter()
            .copied()
            .filter(|model| self.allows(model))
            .collect()
    }
}

/// The models a session may run: its owner's plan access, unless the
/// session's agent runs on its own key, in which case it is that key's
/// provider's models. The plan limits only what Macro pays for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionModels {
    access: ModelAccess,
    agent_key: Option<ModelProvider>,
}

impl SessionModels {
    /// Models from `access`, or from the `agent_key` provider when the
    /// session's agent has a usable key.
    #[must_use]
    pub fn new(access: ModelAccess, agent_key: Option<ModelProvider>) -> Self {
        Self { access, agent_key }
    }

    /// The provider of the agent's key the session's turns run on, if any.
    #[must_use]
    pub fn agent_key(self) -> Option<ModelProvider> {
        self.agent_key
    }

    /// Whether the session may run `model`; runtime support is checked
    /// separately.
    #[must_use]
    pub fn allows(self, model: &str) -> bool {
        match self.agent_key {
            Some(provider) => ModelProvider::of_model(model) == Some(provider),
            None => self.access.allows(model),
        }
    }

    /// Keep a persisted/default model the session may run, a retired one
    /// upgraded to its replacement. Without a key, an
    /// inaccessible one becomes the free model; with one, a model from
    /// another provider (saved before the key) becomes the first `supported`
    /// model the key can run. Keep a saved Gemini 4 selection until the user
    /// can change it explicitly, since its history is provider-specific.
    #[must_use]
    pub fn default_model<'a>(self, configured: &'a str, supported: &[&'a str]) -> &'a str {
        let configured = current_model(configured, CHAT_MODELS);
        if agent_loop::requires_gemini_4_client(configured) {
            return configured;
        }
        match self.agent_key {
            Some(_) if self.allows(configured) => configured,
            Some(_) => supported
                .iter()
                .copied()
                .find(|model| self.allows(model))
                .unwrap_or(configured),
            None => self.access.default_model(configured),
        }
    }

    /// The supported models the session may select.
    #[must_use]
    pub fn models<'a>(self, supported: &[&'a str]) -> Vec<&'a str> {
        supported
            .iter()
            .copied()
            .filter(|model| self.allows(model))
            .collect()
    }
}

/// Failure to resolve or enforce model access. Lookup failures fail closed.
#[derive(Debug, Clone, Copy, thiserror::Error)]
pub enum ModelAccessError {
    /// Permissions could not be resolved for a user owner.
    #[error("unable to load model permissions")]
    Unavailable,
    /// The requested model requires a paid plan.
    #[error("this model requires a paid plan")]
    Forbidden,
}

/// Resolves current access at discovery, handshake, model changes, and execution.
#[async_trait]
pub trait InMemModelAccess: Send + Sync + 'static {
    /// Resolve access for a trusted owner, never a client-provided plan.
    async fn access(&self, owner: &Owner) -> Result<ModelAccess, ModelAccessError>;
}

/// In-memory model policy backed by the owning permissions domain service.
pub struct PermissionModelAccess<P> {
    permissions: P,
}

impl<P> PermissionModelAccess<P> {
    /// Construct the policy with the permissions domain service.
    pub fn new(permissions: P) -> Self {
        Self { permissions }
    }
}

#[async_trait]
impl<P: UserRolesAndPermissionsService> InMemModelAccess for PermissionModelAccess<P> {
    async fn access(&self, owner: &Owner) -> Result<ModelAccess, ModelAccessError> {
        let user = owner.as_user().ok_or(ModelAccessError::Unavailable)?;
        let permissions = self
            .permissions
            .get_user_permissions(user)
            .await
            .map_err(|error| {
                tracing::error!(?error, "unable to load in-memory model permissions");
                ModelAccessError::Unavailable
            })?;
        Ok(
            if permissions.contains(&PermissionId::ReadProfessionalFeatures) {
                ModelAccess::Paid
            } else {
                ModelAccess::Free
            },
        )
    }
}

#[cfg(test)]
mod test;
