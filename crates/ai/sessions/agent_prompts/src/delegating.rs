//! Behavior for the in-process Macro agent when it works through subagents:
//! it answers or delegates, and never calls workspace tools itself.

use crate::types::StaticPrompt;

static TITLE: &str = "Delegating Agent Sessions";

static INSTRUCTIONS: &str = include_str!("delegating.md");

static INTENT: &str = "The model answers simple requests directly and hands every piece of \
workspace work to subagents through Delegate with complete, self-contained tasks, in parallel \
when they are independent; it reuses earlier runs through SearchRuns and ReadRun, and writes \
the final reply itself with mention tags for the items its subagents found.";

/// The preamble of a delegating in-process agent's session.
pub static PROMPT: StaticPrompt<'static> = StaticPrompt::borrowed(TITLE, INSTRUCTIONS, INTENT);
