use super::*;
use crate::domain::models::{AgentMcpServer, AgentMcpServers};
use crate::domain::ports::{BotError, McpAppCatalog};
use harnesses::domain::ports::HarnessError;

/// The harnesses that are agent teammates' computers, all run by Ada.
#[derive(Debug, Clone, Default)]
pub(crate) struct TeamAgentHarnesses(pub(crate) Vec<HarnessId>);

impl HarnessTeamAgents for TeamAgentHarnesses {
    async fn harness_team_agent(
        &self,
        harness_id: HarnessId,
    ) -> Result<Option<MacroUserIdStr<'static>>, HarnessError> {
        Ok(self
            .0
            .contains(&harness_id)
            .then(|| MacroUserIdStr::try_from("macro|agent@example.com".to_owned()).unwrap()))
    }
}

struct KnownApps(&'static [&'static str]);

impl McpAppCatalog for KnownApps {
    async fn is_connectable_app(&self, slug: &str) -> Result<bool, BotError> {
        Ok(self.0.contains(&slug))
    }
}

struct DirectoryDown;

impl McpAppCatalog for DirectoryDown {
    async fn is_connectable_app(&self, slug: &str) -> Result<bool, BotError> {
        Err(BotError::Unavailable(format!(
            "could not verify MCP app {slug}"
        )))
    }
}

fn selected(slug: &str) -> AgentMcpServers {
    AgentMcpServers::Selected {
        servers: vec![AgentMcpServer {
            app_slug: slug.to_owned(),
            server_name: slug.to_owned(),
        }],
    }
}

#[tokio::test]
async fn an_invented_mcp_slug_is_rejected() {
    let error = reject_unknown_mcp_apps(&KnownApps(&["linear"]), &selected("not-a-real-app"), &[])
        .await
        .expect_err("invented slug");
    assert!(matches!(error, BotError::BadRequest(message) if message.contains("not-a-real-app")));
}

#[tokio::test]
async fn a_listed_mcp_slug_is_accepted() {
    reject_unknown_mcp_apps(&KnownApps(&["linear"]), &selected("linear"), &[])
        .await
        .expect("linear is listed");
}

#[tokio::test]
async fn a_slug_already_on_the_agent_is_not_looked_up_again() {
    let already = selected("made-up").servers().to_vec();
    reject_unknown_mcp_apps(&DirectoryDown, &selected("made-up"), &already)
        .await
        .expect("unchanged slug skips the directory");
}

#[tokio::test]
async fn a_directory_that_cannot_answer_refuses_the_write() {
    let error = reject_unknown_mcp_apps(&DirectoryDown, &selected("linear"), &[])
        .await
        .expect_err("directory down");
    assert!(matches!(error, BotError::Unavailable(_)));
}

#[test]
fn persona_cannot_bypass_a_harness_that_requires_prompts() {
    assert!(validate_permission_bypass(false, Some(true)).is_err());
    for choice in [None, Some(false)] {
        assert!(validate_permission_bypass(false, choice).is_ok());
    }
    for choice in [None, Some(false), Some(true)] {
        assert!(validate_permission_bypass(true, choice).is_ok());
    }
}

#[test]
fn a_new_bot_cannot_take_grok_builds_handle_or_its_former_one() {
    for handle in ["build", "cursor", "macro", "codex"] {
        let error = reject_system_handle(handle, None).expect_err(handle);
        assert!(matches!(error, BotError::BadRequest(_)), "{handle}");
    }
    assert!(reject_system_handle("builder", None).is_ok());
}

#[test]
fn a_bot_that_already_holds_a_reserved_handle_keeps_it() {
    assert!(reject_system_handle("build", Some("build")).is_ok());
    assert!(reject_system_handle("cursor", Some("build")).is_err());
}
