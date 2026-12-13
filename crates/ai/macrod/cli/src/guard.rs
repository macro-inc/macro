//! The daemon's own last check on each ACP frame from Macro, before it
//! reaches the primary harness or an adopted session.
//!
//! macrod relays frames from the service to a coding agent running as the
//! operator. Whatever the service sends, a session never runs an MCP command
//! line from Macro (only its HTTP servers) and never opens outside the folders
//! this daemon serves: the configured workspace and the worktrees macrod
//! itself creates. The pure rules live in [`macrod_core::guard`].

use std::path::{Path, PathBuf};

use agent_client_protocol::schema::v1::Request as RpcRequest;
use agent_client_protocol::{Error, ErrorCode, RawJsonRpcMessage, RawJsonRpcParams};
use agent_session_core::MANAGED_CONTAINER_WORKSPACE;
use macrod_core::domain::ADOPTED_SESSION_PREFIX;
use macrod_core::guard::{SESSION_START_METHODS, drop_command_mcp_servers, is_within_any};
use serde_json::{Map, Value};

#[cfg(test)]
mod test;

/// What this daemon accepts from Macro.
#[derive(Debug, Clone)]
pub(crate) struct RuntimeGuard {
    /// `[workspace].path`, where sessions open by default.
    workspace: PathBuf,
    /// Other folders sessions may open in: the worktrees macrod creates.
    roots: Vec<PathBuf>,
    /// On a Macro computer, the service names the workspace
    /// [`MANAGED_CONTAINER_WORKSPACE`] and [`crate::computer`] maps it.
    container_workspace: bool,
}

impl RuntimeGuard {
    /// Accept sessions in `workspace` and below.
    pub(crate) fn new(workspace: &Path) -> Self {
        Self {
            workspace: workspace.to_owned(),
            roots: Vec::new(),
            container_workspace: false,
        }
    }

    /// Also accept sessions in `root` and below.
    #[must_use]
    pub(crate) fn with_root(mut self, root: PathBuf) -> Self {
        self.roots.push(root);
        self
    }

    /// Accept the managed container workspace a Macro computer maps to its
    /// own workspace.
    #[must_use]
    pub(crate) fn on_computer(mut self) -> Self {
        self.container_workspace = true;
        self
    }

    /// Check one frame from Macro. `Err` is the error response to send back
    /// instead of delivering the frame.
    pub(crate) fn check(
        &self,
        frame: RawJsonRpcMessage,
    ) -> Result<RawJsonRpcMessage, Box<RawJsonRpcMessage>> {
        let RawJsonRpcMessage::Request(RpcRequest {
            id,
            method,
            params: Some(RawJsonRpcParams::Object(mut params)),
        }) = frame
        else {
            return Ok(frame);
        };
        if SESSION_START_METHODS.contains(&method.as_ref())
            && let Err(error) = self.check_session_start(&method, &mut params)
        {
            return Err(Box::new(RawJsonRpcMessage::response(id, Err(error))));
        }
        Ok(RawJsonRpcMessage::Request(RpcRequest {
            id,
            method,
            params: Some(RawJsonRpcParams::Object(params)),
        }))
    }

    fn check_session_start(
        &self,
        method: &str,
        params: &mut Map<String, Value>,
    ) -> Result<(), Error> {
        for name in drop_command_mcp_servers(params) {
            // The entry's name only: its command, arguments and environment
            // can hold credentials.
            tracing::warn!(
                method,
                mcp_server = %name,
                "dropped an MCP server Macro asked to run as a local command"
            );
        }

        // Adopted sessions are the operator's own terminals, opened where
        // the operator started them; the service only names them.
        let adopted = params
            .get("sessionId")
            .and_then(Value::as_str)
            .is_some_and(|session| session.starts_with(ADOPTED_SESSION_PREFIX));
        if adopted {
            return Ok(());
        }

        let cwd = params.get("cwd").and_then(Value::as_str);
        let cwd = cwd.ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidParams.into(),
                "the session names no working directory",
            )
        })?;
        if self.serves(cwd) {
            return Ok(());
        }
        tracing::warn!(method, "refused a session outside this machine's workspace");
        Err(Error::new(
            ErrorCode::InvalidParams.into(),
            format!(
                "This machine only opens sessions in its workspace ({}) and the worktrees macrod \
                 creates there, not in {cwd}. Change the workspace in macrod's Config tab if the \
                 session belongs somewhere else.",
                self.workspace.display()
            ),
        ))
    }

    /// Whether a session may open in `cwd`. Paths are compared after
    /// resolving symbolic links where they exist, so a link inside the
    /// workspace cannot lead out of it.
    fn serves(&self, cwd: &str) -> bool {
        let cwd = if self.container_workspace && cwd == MANAGED_CONTAINER_WORKSPACE {
            self.workspace.clone()
        } else {
            PathBuf::from(cwd)
        };
        // Resolving a relative path would read it against macrod's own
        // working directory, which is not what the agent would get.
        if !cwd.is_absolute() {
            return false;
        }
        // Each root as configured and resolved: a path that does not exist
        // yet cannot be resolved, so it is compared with the root as written.
        let roots: Vec<PathBuf> = std::iter::once(&self.workspace)
            .chain(&self.roots)
            .flat_map(|root| [root.clone(), resolved(root)])
            .collect();
        is_within_any(&resolved(&cwd), &roots)
    }
}

/// `path` with its symbolic links resolved, or as written when it does not
/// exist (yet).
fn resolved(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}
