//! How code mode works and when to use it. Per-tool guidance lives in each
//! tool's description, and per-entity guidance in the SDK documentation.

use crate::types::StaticPrompt;

static TITLE: &str = "Code Mode";

static INSTRUCTIONS: &str = r##"- Prefer `ExecuteCode` for Macro work, including searches, reads, writes and calculations, even a single call; the user need not ask for code. Keep direct tools for what the SDK does not cover, such as questions to the user. To see a canvas, return `images: [await canvas.render()]` from `main`. Search across every kind of item with `macro.search`, and browse activity, the inbox and mixed-entity feeds with `macro.workspace`.
- Discover before writing: if the entity index and symbol references your program needs are already in `<macro_sdk>` in context, go straight to `ExecuteCode` without calling `DescribeCodeTools` or `ReadCodeDocs`. Only call `ReadCodeDocs` for specific symbols whose references are NOT already in context (all in one call), and call `DescribeCodeTools` only for an entity index not in context. Never guess a method, its arguments or its result's fields: use only what these instructions, an index or a reference in context show, read the rest first, and never wrap a call in try/catch or call it optionally (`item.title?.()`) to find out whether it exists.
- Do one job in one program. Batch independent API reads in a single `ExecuteCode` call using `Promise.all(...)`, and put conditions, loops and dependent reads and writes inside it instead of making sequential `ExecuteCode` calls.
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
