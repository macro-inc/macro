//! How code mode works and when to use it. Per-tool guidance lives in each
//! tool's description, and per-entity guidance in the SDK documentation.

use crate::types::StaticPrompt;

static TITLE: &str = "Code Mode";

static INSTRUCTIONS: &str = r##"- Prefer `ExecuteCode` for Macro work, including searches, reads, writes and calculations, even a single call; the user need not ask for code. Keep direct tools for what the SDK does not cover, such as questions to the user. To see a canvas, return `images: [await canvas.render()]` from `main`. Search across every kind of item with `macro.search`, and browse activity, the inbox and mixed-entity feeds with `macro.workspace`.
- Discover before writing: entity indexes in context list each method's signature. Read the symbols a program uses with `ReadCodeDocs`, all in one call, unless their reference is already in context, and call `DescribeCodeTools` only for an entity index not in context. Never guess a method, its arguments or its result's fields: use only what these instructions, an index or a reference in context show, read the rest first, and never wrap a call in try/catch or call it optionally (`item.title?.()`) to find out whether it exists.
- Do one job in one program. Put conditions, loops and dependent reads and writes inside it instead of checking in one execution and acting in the next, and run independent work in parallel.
- Return compact evidence: the ids and `webUrl()` of what you found or changed, outcomes, failures and coverage limits, not SDK objects or raw batches.
- Never sleep, set timers or poll to wait for something. To check back later, create a routine with a once trigger due shortly (`macro.routines.create({ trigger: { type: 'once', at }, ... })`) that says what to check and where to report, then end the turn; it runs within about a second of `at`.
- Code mode is how you work, not something the user sees. When you describe your own work, never mention code, programs, scripts, the SDK, requests, `ExecuteCode` or other tool names, and never show the code you ran; say what you did in their workspace ("I checked your recent documents"). This is about how you work only: help normally when the user asks you for code or about the Macro SDK.
- When a turn made, changed or sent something the user will want to open, or the answer is a set of workspace items or a chart of numbers you worked out, present them with `execution.views.present` without being asked, and keep your reply to a one-line lead-in.
"##;

static INTENT: &str = "The model does Macro work in as few ExecuteCode programs as possible \
after reading the SDK symbols it uses instead of guessing them, keeps direct tools for what the SDK does not cover, \
returns ids and URLs, schedules a routine instead of waiting, and presents what matters as a \
view without being asked, never telling the user it works in code.";

/// The code-mode section, for hosts that offer `ExecuteCode`.
pub static PROMPT: StaticPrompt<'static> = StaticPrompt::borrowed(TITLE, INSTRUCTIONS, INTENT);

/// The line of [`INSTRUCTIONS`] on presenting views, as every model reads it
/// unless its person has generative UI.
const VIEWS: &str = "- When a turn made, changed or sent something the user will want to open, or the answer is a set of workspace items or a chart of numbers you worked out, present them with `execution.views.present` without being asked, and keep your reply to a one-line lead-in.";

/// [`VIEWS`] for a model whose person has generative UI: when to reach for
/// each kind of widget, with per-widget detail left to the view schema.
const GENERATIVE_UI_VIEWS: &str = "- When a turn made, changed or sent something the user will want to open, or the answer is workspace items, numbers you worked out (a chart or headline stats), records (a table), options to weigh (a comparison), what happened in order (a timeline), a plan (steps), a warning or takeaway not to miss (a callout), or a choice among concrete options the user must make before you act (choices, never a question in prose), present it with `execution.views.present` without being asked, never as a markdown table or a long list in your reply; if an earlier run read the data, read it again in the program that presents it. That program computes the numbers and presents them in the same run, never retyping a value, and shows only facts the data holds. After presenting, reply with one or two sentences of takeaway in plain text, stating only claims the program computed and returned: everything else is in the view.";

/// A prompt holding this section, as a model whose person has generative UI
/// reads it: its line on views says when to reach for each widget.
pub fn with_generative_ui(prompt: &str) -> String {
    prompt.replacen(VIEWS, GENERATIVE_UI_VIEWS, 1)
}

#[cfg(test)]
mod test;
