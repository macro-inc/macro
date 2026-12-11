use crate::cognition::model::stream::ToolSet;
use agent_tools::{AiToolSet, ToolServiceContext};
use integrations_core::mcp_runtime::McpHandle;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use std::sync::{Arc, LazyLock};
use {
    integrations_core::mcp_runtime::UserMcpTools, integrations_core::service::McpConnectionsService,
};

#[cfg(test)]
mod test;

/// The tools this service runs for a turn, as one dispatchable set.
pub(crate) type SelectedTools<Context> = Arc<dyn ai_toolset::ToolSet<Context> + Send + Sync>;

/// Database-only agent instructions: the base prompt and how Macro databases
/// work, from `DatabaseNamespace`'s `@agent` guidance.
static DATABASE_TOOL_USE_PROMPT: LazyLock<String> = LazyLock::new(|| {
    format!(
        "{}# Macro databases\n{}\n",
        agent_prompts::BASE_PROMPT,
        agent_code_mode_core::entity_guide("databases").unwrap_or_default()
    )
});

/// Whether the request's session is a scoped hidden one (a generation, a run
/// that sends nothing, or a routine dry run) asking for tools. Its chats and completions take
/// none: tools run here with the person's full access, past the scope its
/// credential carries.
pub(crate) fn tools_refused_to_current_session(selection: &ToolSet) -> bool {
    agent_attribution::context::current_scope().is_some() && !matches!(selection, ToolSet::None)
}

/// The system prompt that describes the tools `selection` grants.
pub(crate) fn choose_tools_prompt<'a>(
    selection: &ToolSet,
    all_tools_prompt: &'a (dyn std::fmt::Display + Sync),
) -> &'a (dyn std::fmt::Display + Sync) {
    match selection {
        ToolSet::All => all_tools_prompt,
        ToolSet::None => &agent_prompts::BASE_PROMPT,
        ToolSet::DatabasesReadOnly => &agent_prompts::DATABASE_READ_ONLY_TOOL_USE_PROMPT,
        ToolSet::Databases => &*DATABASE_TOOL_USE_PROMPT,
    }
}

/// Keep the database dialect and parameter reference in both discovery and
/// formatting. Tool descriptions come from the registered schemas, so frontend
/// callers cannot drift onto a second, obsolete copy of the SQL grammar.
pub(crate) fn structured_completion_prompt(
    selection: &ToolSet,
    all_tools_prompt: &(dyn std::fmt::Display + Sync),
    additional_instructions: Option<&str>,
    schemas: &[ai_toolset::RequestSchema],
) -> String {
    let mut prompt = choose_tools_prompt(selection, all_tools_prompt).to_string();
    if matches!(selection, ToolSet::Databases | ToolSet::DatabasesReadOnly) {
        prompt.push_str("\n## Registered database tools\nThese are the available tools and their authoritative reference. Read-only host restrictions override any write examples in a shared tool description.\n");
        for tool in schemas {
            prompt.push_str(&format!(
                "\n### {}\n{:#}\n",
                tool.name,
                tool.schema.as_value()
            ));
        }
    }
    if let Some(instructions) = additional_instructions {
        prompt.push('\n');
        prompt.push_str(instructions);
    }
    prompt
}

/// The service's tools for `selection`: a database toolset, or every static
/// tool plus the user's connectors.
pub(crate) async fn service_tools<
    S: McpConnectionsService<Server = McpServer, Tools = UserMcpTools>,
>(
    selection: &ToolSet,
    static_tools: Arc<AiToolSet>,
    connectors: &S,
    user_id: &MacroUserIdStr<'static>,
) -> SelectedTools<ToolServiceContext> {
    select_tools(
        selection,
        async {
            let tools: SelectedTools<ToolServiceContext> = Arc::new(agent_tools::database_tools());
            tools
        },
        async {
            let tools: SelectedTools<ToolServiceContext> =
                Arc::new(agent_tools::database_read_only_tools());
            tools
        },
        async {
            let mcp_tools = user_mcp_tools(connectors, user_id).await;
            let tools: SelectedTools<ToolServiceContext> =
                Arc::new(mcp_toolset::CombinedToolSet::new(static_tools, mcp_tools));
            tools
        },
    )
    .await
}

/// The tools of every connection the rules leave usable for `user_id`. A
/// failed listing loads none: chat still answers, without connectors.
pub(crate) async fn user_mcp_tools<
    S: McpConnectionsService<Server = McpServer, Tools = UserMcpTools>,
>(
    connectors: &S,
    user_id: &MacroUserIdStr<'static>,
) -> UserMcpTools {
    // A chat in the app: the user's own calls.
    let handles: Vec<McpHandle> = match connectors
        .connections(user_id, integrations_core::served::Actor::User)
        .await
    {
        Ok(connections) => connections.handles().cloned().collect(),
        Err(error) => {
            tracing::warn!(error = ?error, "could not list the user's connections; loading no MCP tools");
            Vec::new()
        }
    };
    connectors.toolset(&handles).await
}

/// Select actual capabilities before polling discovery. Restricting the prompt
/// alone does not remove tools, and scoped requests must not load connectors.
pub(crate) async fn select_tools<Context: Send + Sync + 'static>(
    selection: &ToolSet,
    database_tools: impl Future<Output = SelectedTools<Context>>,
    database_read_only_tools: impl Future<Output = SelectedTools<Context>>,
    all_tools: impl Future<Output = SelectedTools<Context>>,
) -> SelectedTools<Context> {
    match selection {
        ToolSet::None => Arc::new(ai_toolset::AsyncToolCollection::new()),
        ToolSet::Databases => database_tools.await,
        ToolSet::DatabasesReadOnly => database_read_only_tools.await,
        ToolSet::All => all_tools.await,
    }
}
