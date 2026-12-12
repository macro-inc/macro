//! `ShowPermissions` and `ChangePermissions`: the agent's view of what it may
//! do, listed only on turns whose code-mode kind is Permissions.
use agent_code_mode_core::permission_settings::{
    PermissionChange, PermissionSettings, PermissionSettingsError, PermissionSubject,
    PermissionsChanged, PermissionsShown,
};
use agent_code_mode_core::permissions::Target;
use agent_session_core::model::{AgentSession, session_owner_user};
use ai_toolset::{
    AsyncTool, AsyncToolCollection, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations,
    ToolCallError, ToolResult,
};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

#[cfg(test)]
mod test;

/// What the permission tools act on: the session they were called in.
#[derive(Clone)]
pub struct PermissionToolContext {
    /// Showing and changing permissions.
    pub permissions: PermissionSettings,
    /// The session authenticated by the request; its owner's policy applies.
    pub session: AgentSession,
}

impl PermissionToolContext {
    fn subject(&self) -> Result<PermissionSubject, ToolCallError> {
        let user = session_owner_user(&self.session.owner_id).map_err(|error| ToolCallError {
            description:
                "This session has no owner whose permissions apply; nothing was read or changed."
                    .into(),
            internal_error: anyhow::Error::msg(error.to_string()),
        })?;
        Ok(PermissionSubject {
            user,
            agent: self.session.bot_id,
            // The states a run's calls resolve to: its conversation's.
            session: self.session.conversation_id(),
        })
    }
}

/// The permission tools, for turns whose kind is Permissions.
pub fn permission_toolset() -> AsyncToolCollection<PermissionToolContext> {
    AsyncToolCollection::new()
        .add_tool::<ShowPermissions, PermissionToolContext>()
        .add_tool::<ChangePermissions, PermissionToolContext>()
}

/// Show the person what the agent may do.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "ShowPermissions",
    description = include_str!("permission_tools/show_permissions.md")
)]
pub struct ShowPermissions {
    /// Which permissions to show.
    #[serde(default)]
    #[schemars(
        description = "Optional; omit to show each kind and every setting on your policy. Each is { kind } (read, write, send or delete), { entity, kind } for one SDK entity's methods of that kind, or { method } for one method key as called, e.g. Task.rename. At most 50."
    )]
    pub targets: Option<Vec<Target>>,
    /// Why, for the person.
    #[serde(default)]
    #[schemars(
        description = "Optional; one plain sentence for the person on why you are showing these."
    )]
    pub reason: Option<String>,
}

impl ToolAnnotated for ShowPermissions {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Show permissions");
}

#[async_trait]
impl AsyncTool<PermissionToolContext> for ShowPermissions {
    type Output = PermissionsShown;

    async fn call(
        &self,
        context: ServiceContext<PermissionToolContext>,
        _request: RequestContext,
    ) -> ToolResult<Self::Output> {
        let subject = context.subject()?;
        context
            .permissions
            .show(
                &subject,
                self.targets.clone().unwrap_or_default(),
                self.reason.clone(),
            )
            .await
            .map_err(tool_error)
    }
}

/// Change what the agent may do: tighten at once, propose anything looser.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "ChangePermissions",
    description = include_str!("permission_tools/change_permissions.md")
)]
pub struct ChangePermissions {
    /// The settings to make.
    #[schemars(
        description = "1 to 50 settings, each { target, state }. target is { kind } (read, write, send or delete), { entity, kind } for one SDK entity's methods of that kind, or { method } for one method key as called, e.g. Task.rename. state is allow, ask or deny."
    )]
    pub set: Vec<PermissionChange>,
    /// Why, for the person.
    #[schemars(description = "One plain sentence for the person on why, shown on the card.")]
    pub reason: String,
}

impl ToolAnnotated for ChangePermissions {
    const ANNOTATIONS: ToolAnnotations =
        ToolAnnotations::destructive("Change permissions").with_idempotent();
}

#[async_trait]
impl AsyncTool<PermissionToolContext> for ChangePermissions {
    type Output = PermissionsChanged;

    async fn call(
        &self,
        context: ServiceContext<PermissionToolContext>,
        _request: RequestContext,
    ) -> ToolResult<Self::Output> {
        let subject = context.subject()?;
        context
            .permissions
            .change(&subject, self.set.clone(), self.reason.clone())
            .await
            .map_err(tool_error)
    }
}

fn tool_error(error: PermissionSettingsError) -> ToolCallError {
    let internal_error = match &error {
        PermissionSettingsError::Invalid(_) => anyhow::Error::msg("invalid permission request"),
        PermissionSettingsError::Unavailable(cause) => anyhow::Error::msg(format!("{cause:?}")),
    };
    ToolCallError {
        description: error.to_string(),
        internal_error,
    }
}
