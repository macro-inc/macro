//! Pure dialog-to-ACP permission planning shared by `herdr-acp` and
//! `AdoptedSessionManager`.
//!
//! All harness-specific screen scraping stays inside [`HarnessAdapter`]; this
//! module turns a recognized [`PermissionDialog`] into ACP option arrays,
//! parses the client's selected option, and computes the exact [`LogicalKey`]
//! and optional standing-approval key to record.

use agent_client_protocol::schema::v1::{RequestPermissionOutcome, RequestPermissionResponse};
use serde_json::{Value, json};

use crate::adapter::{
    HarnessAdapter, NativeAlwaysChoice, OpenTool, PermissionDialog, ToolTrackAction,
};
use crate::domain::LogicalKey;

pub const ALLOW: &str = "allow";
pub const ALWAYS: &str = "always";
pub const REJECT: &str = "reject";

/// How "Always allow" is carried out for one dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Always {
    /// Press the dialog's own answer; the native agent remembers it.
    Native(NativeAlwaysChoice),
    /// Approve once, and auto-approve this scope's later dialogs in the session.
    Standing { tool: String, name: String },
}

impl Always {
    /// Derive the "Always allow" behavior for a recognized [`PermissionDialog`].
    #[must_use]
    pub fn from_dialog(dialog: &PermissionDialog) -> Option<Self> {
        if let Some(native) = &dialog.native_always {
            return Some(Self::Native(native.clone()));
        }
        dialog.standing_scope.as_ref().map(|scope| Self::Standing {
            tool: scope.key.clone(),
            name: format!("Always allow {} in this session", scope.display),
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Native(native) => &native.label,
            Self::Standing { name, .. } => name,
        }
    }

    /// The standing dedup key when this choice is backed by session-local
    /// auto-approval rather than a native shortcut.
    #[must_use]
    pub fn standing_key(&self) -> Option<&str> {
        match self {
            Self::Native(_) => None,
            Self::Standing { tool, .. } => Some(tool.as_str()),
        }
    }
}

/// Complete pure plan for presenting and answering one permission dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionPlan {
    pub tool_call_id: String,
    pub title: String,
    pub approve_key: LogicalKey,
    pub reject_key: LogicalKey,
    pub always: Option<Always>,
}

impl PermissionPlan {
    /// Build a plan from a recognized [`PermissionDialog`], an optional
    /// transcript-derived [`OpenTool`], and a fallback tool-call ID.
    #[must_use]
    pub fn build(
        dialog: &PermissionDialog,
        open_tool: Option<&OpenTool>,
        fallback_tool_id: String,
    ) -> Self {
        let (tool_call_id, title) = match open_tool {
            Some(tool) => (tool.id.clone(), tool.title.clone()),
            None => (fallback_tool_id, dialog.title.clone()),
        };
        Self {
            tool_call_id,
            title,
            approve_key: dialog.approve_key,
            reject_key: dialog.reject_key,
            always: Always::from_dialog(dialog),
        }
    }

    /// Build the ACP `options` JSON array for `session/request_permission`.
    #[must_use]
    pub fn options_json(&self) -> Value {
        permission_options(self.always.as_ref())
    }

    /// Resolve a user's selected ACP option ID into the exact keypress to send
    /// and an optional standing-approval scope to remember.
    #[must_use]
    pub fn resolve_choice(self, choice: Option<&str>) -> Option<(LogicalKey, Option<String>)> {
        key_for_choice(choice, self.approve_key, self.reject_key, self.always)
    }
}

/// Build the ACP `options` array offered for one permission dialog.
#[must_use]
pub fn permission_options(always: Option<&Always>) -> Value {
    let mut options = vec![json!({"optionId": ALLOW, "name": "Allow once", "kind": "allow_once"})];
    if let Some(always) = always {
        options.push(json!({"optionId": ALWAYS, "name": always.name(), "kind": "allow_always"}));
    }
    options.push(json!({"optionId": REJECT, "name": "Reject", "kind": "reject_once"}));
    Value::Array(options)
}

/// Extract the selected option ID from a `session/request_permission` response.
#[must_use]
pub fn selected_option(answer: &Value) -> Option<String> {
    let response: RequestPermissionResponse = serde_json::from_value(answer.clone()).ok()?;
    match response.outcome {
        RequestPermissionOutcome::Selected(selected) => Some(selected.option_id.0.to_string()),
        _ => None,
    }
}

/// Map a selected option ID to `(key_to_press, optional_standing_tool_to_remember)`.
#[must_use]
pub fn key_for_choice(
    choice: Option<&str>,
    approve_key: LogicalKey,
    reject_key: LogicalKey,
    always: Option<Always>,
) -> Option<(LogicalKey, Option<String>)> {
    match (choice, always) {
        (Some(ALLOW), _) => Some((approve_key, None)),
        (Some(ALWAYS), Some(Always::Native(native))) => Some((native.key, None)),
        (Some(ALWAYS), Some(Always::Standing { tool, .. })) => Some((approve_key, Some(tool))),
        (Some(REJECT), _) => Some((reject_key, None)),
        _ => None,
    }
}

/// Update `open_tool` using the given harness adapter's `track_open_tool`.
pub fn apply_tool_track_action(
    adapter: &dyn HarnessAdapter,
    open_tool: &mut Option<OpenTool>,
    update: &Value,
) {
    match adapter.track_open_tool(update) {
        ToolTrackAction::Opened(tool) => {
            *open_tool = Some(tool);
        }
        ToolTrackAction::Closed { id }
            if open_tool.as_ref().map(|open| open.id.as_str()) == Some(id.as_str()) =>
        {
            *open_tool = None;
        }
        ToolTrackAction::Closed { .. } | ToolTrackAction::None => {}
    }
}
