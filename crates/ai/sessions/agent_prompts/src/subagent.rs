//! The role a subagent run plays: one delegated task, done with its tools,
//! reported back to the agent that delegated it. Added after the persona's
//! own instructions, which the run keeps.

/// The subagent role block, the same for every run so it never varies what
/// precedes a run's task in its prompt.
pub static PROMPT: &str = include_str!("subagent.md");
