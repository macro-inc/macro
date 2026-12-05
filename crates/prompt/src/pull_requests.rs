//! How a coding agent finishes a pull request.
//!
//! Shared by the instructions external MCP clients receive and the internal
//! MCP instructions coding agents receive, so both say the same thing.

use crate::types::StaticPrompt;

/// Standing instruction for opening a pull request a person can merge.
pub const READY_PULL_REQUEST: &str = "When you open a pull request, open it ready for review, not as a draft, and get CI passing before you hand it off. A draft, or a pull request whose checks are failing or still running, is not finished. If it was created as a draft, mark it ready for review.";

/// Keeps Macro links out of GitHub: registering the pull request already links
/// it to the session in Macro, and Macro URLs in public-facing GitHub text leak
/// internal content.
pub const NO_MACRO_LINKS: &str = "Registering the pull request links it to this session in Macro, so never put the session_url, or any other Macro link (anything on macro.com: tasks, channels, chats, documents, sessions), in the pull request title, description or commit messages. Name a Macro task by its reference (for example MACRO-7029) or in plain words, never by its URL; link GitHub issues if there are any.";

/// Keeps Macro's view of a session's work honest: a turn ending is not the work being done.
pub const WORK_STATUS: &str = "Keep Macro's view of your work honest with macro_internal.set_work_status: report working when you start on a request, needs_you when you stop to wait on the person, and done only once everything asked is finished and verified. Ending your turn is not done: if work you started is still running (a build, CI, a helper agent), leave it at working. When a new request arrives after done, report working again.";

/// The pull-request section of the instructions for external MCP clients,
/// which may be coding agents. In-app hosts have no repository to work in.
pub static PROMPT: StaticPrompt<'static> = StaticPrompt::borrowed(
    "Pull Requests",
    READY_PULL_REQUEST,
    "Pull requests are opened ready for review with CI passing, never left as drafts.",
);

/// Instructions advertised by Macro Internal MCP to coding agents.
pub fn internal_mcp_instructions() -> String {
    format!(
        "When you create or start working on a pull request, register its URL with Macro using macro_internal.set_pull_request. \
         {NO_MACRO_LINKS} \
         {READY_PULL_REQUEST} \
         Save any screenshot or screen recording meant for the user into your artifacts directory and refer to it in prose by file name only, never by a sandbox path: Macro re-hosts uploaded artifacts and cannot reach files anywhere else. \
         {WORK_STATUS}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_mcp_instructions_include_registration_and_a_ready_pull_request() {
        let instructions = internal_mcp_instructions();
        assert!(instructions.contains("macro_internal.set_pull_request"));
        assert!(instructions.contains("register its URL"));
        assert!(instructions.contains(NO_MACRO_LINKS));
        assert!(!instructions.contains("link it in the pull request description"));
        assert!(instructions.contains(READY_PULL_REQUEST));
        assert!(instructions.contains("artifacts directory"));
    }

    #[test]
    fn internal_mcp_instructions_say_a_finished_turn_is_not_finished_work() {
        let instructions = internal_mcp_instructions();
        assert!(instructions.contains(WORK_STATUS));
        assert!(instructions.contains("macro_internal.set_work_status"));
        assert!(instructions.contains("Ending your turn is not done"));
    }
}
