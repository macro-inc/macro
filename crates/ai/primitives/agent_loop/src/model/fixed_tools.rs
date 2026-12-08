//! Keeps a session's request `tools` fixed while it loads catalog tools or
//! its catalog changes, for every provider.
//!
//! A loaded tool is registered with the live tool server so rig can run it,
//! but it never reaches the provider's `tools`: the model calls it through
//! [`CALL_LOADED_TOOL`], and every call to it in the history is written as
//! such a call (see [`crate::loaded_tool_call`]).

use crate::agent_loop::ToolSearch;
use crate::loaded_tool_call::{unwrap_and_coerce, wrap};
use ai_toolset::SearchableTool;
use ai_toolset::tool_search::CALL_LOADED_TOOL;
use rig_core::completion::{
    CompletionError, CompletionModel, CompletionRequest, CompletionResponse,
};
use rig_core::message::{AssistantContent, Message, ToolFunction};
use rig_core::streaming::StreamingCompletionResponse;
use std::collections::HashSet;
use std::sync::Arc;

/// A completion model whose requests declare only the session's eager tools
/// and [`CALL_LOADED_TOOL`].
#[derive(Clone)]
pub(crate) struct FixedToolsModel<M> {
    inner: M,
    /// The session's eager tool names; `None` sends requests as they are.
    eager: Option<Arc<HashSet<String>>>,
    /// The session's searchable catalog, used to normalize coerced arguments
    /// consistently across live and replayed requests.
    catalog: Arc<Vec<SearchableTool>>,
}

impl<M> FixedToolsModel<M> {
    /// Requests of a session that loads tools on demand when `tool_search`
    /// says it does, and are sent as they are otherwise.
    pub(crate) fn new(inner: M, tool_search: &ToolSearch) -> Self {
        Self {
            inner,
            eager: tool_search
                .loads_on_demand()
                .then(|| tool_search.eager.clone()),
            catalog: tool_search.catalog.clone(),
        }
    }

    /// Requests sent as they are: the provider loads tools another way.
    pub(crate) fn unchanged(inner: M) -> Self {
        Self {
            inner,
            eager: None,
            catalog: Arc::default(),
        }
    }

    fn lay_out(&self, mut request: CompletionRequest) -> CompletionRequest {
        let Some(eager) = &self.eager else {
            return request;
        };
        let declared = |name: &str| eager.contains(name) || name == CALL_LOADED_TOOL;
        request.tools.retain(|tool| declared(&tool.name));
        // A call to anything else is to a loaded tool, whether the catalog
        // still holds it or not: written the same way on every request.
        for message in request.chat_history.iter_mut() {
            let Message::Assistant { content, .. } = message else {
                continue;
            };
            for content in content.iter_mut() {
                let AssistantContent::ToolCall(call) = content else {
                    continue;
                };
                let (name, arguments) = match unwrap_and_coerce(
                    &self.catalog,
                    &call.function.name,
                    &call.function.arguments,
                ) {
                    Some(loaded) => loaded,
                    None if !declared(&call.function.name) => {
                        (call.function.name.clone(), call.function.arguments.clone())
                    }
                    None => continue,
                };
                call.function =
                    ToolFunction::new(CALL_LOADED_TOOL.to_owned(), wrap(&name, &arguments));
            }
        }
        request
    }
}

impl<M: CompletionModel> CompletionModel for FixedToolsModel<M> {
    type Response = M::Response;
    type StreamingResponse = M::StreamingResponse;
    type Client = M::Client;

    fn make(client: &Self::Client, model: impl Into<String>) -> Self {
        Self::unchanged(M::make(client, model))
    }

    async fn completion(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse<Self::Response>, CompletionError> {
        self.inner.completion(self.lay_out(request)).await
    }

    async fn stream(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamingCompletionResponse<Self::StreamingResponse>, CompletionError> {
        self.inner.stream(self.lay_out(request)).await
    }

    fn composes_native_output_with_tools(&self) -> bool {
        self.inner.composes_native_output_with_tools()
    }
}
