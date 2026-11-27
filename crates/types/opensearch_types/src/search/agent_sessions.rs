//! Folded agent-session search arguments.

/// Which fields of a folded conversation to search.
#[derive(Debug, Default, Clone, Copy)]
pub enum AgentSessionSearchMode {
    /// Only the session name.
    Name,
    /// Only folded messages.
    #[default]
    Content,
    /// Either the name or folded messages.
    NameContent,
}

/// Arguments resolved by the search service from current database access.
#[derive(Debug, Default, Clone)]
pub struct AgentSessionSearchArgs {
    /// Every term must match in the same session.
    pub terms: Vec<String>,
    /// Authorized session UUIDs. An empty list must never search all sessions.
    pub session_ids: Vec<String>,
    /// Name/content selection.
    pub mode: AgentSessionSearchMode,
}
