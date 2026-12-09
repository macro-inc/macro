---
pr: 14943
title: "fix(agent-inmem): never let the fast opener complete follow-up turns"
date: 2026-12-08
area: "agent-inmem"
crates:
  - "agent_inmem"
paths:
  - "checks/checks/python/macro_email_domain.py"
  - "crates/ai/sessions/agent_inmem/inbound/src/rig_engine.rs"
  - "crates/ai/sessions/agent_inmem/inbound/src/rig_engine/measure_prompt_cache.rs"
  - "crates/ai/sessions/agent_inmem/inbound/src/rig_engine/opener.rs"
  - "crates/ai/sessions/agent_inmem/inbound/src/rig_engine/test.rs"
severity: user-facing
source: written
---

# fix(agent-inmem): never let the fast opener complete follow-up turns

[#14943](https://github.com/macro-inc/macro/pull/14943).

## Symptom

On follow-up turns, the fast opener model could answer a short confirmation (`"yes"`) or status check (`"did you do it?"`) with an affirmative line and cancel the main model before it executed or checked the pending action.

## Root cause

Three compounding flaws in `crates/ai/sessions/agent_inmem/inbound/src/rig_engine/opener.rs` and `rig_engine.rs`:

1. Follow-up turns (`follow_up == true`) still permitted `Verdict::Complete` and called `loop_cancel.cancel()`.
2. The wire format placed `true|` / `false|` at the start of the line (before the fast model wrote its text) and listed `"acknowledgements"` as eligible for `true`.
3. `opener::transcript()` ignored all non-text `AssistantMessagePart` variants, stripping prior tool calls (`ToolCall`, `McpToolCall`, `ToolCallErr`) and dropping tool-only assistant turns from the transcript.

## Fix

- Enforced in Rust that follow-up turns (`opener::is_follow_up`) use `FollowUpOutcome`, which has no `Complete` variant: `<line>|false` opens the reply, `skip|` emits nothing, and any unexpected `|true` is refused without emitting text or cancelling `loop_cancel`.
- Moved Turn-1 verdicts to the end of the line (`<line>|true` / `<line>|false`) with a streaming `SuffixBuffer` that prevents delimiter leakage across arbitrary UTF-8 chunk boundaries, newline tails, or timeouts.
- Removed `"acknowledgements"` from the Turn-1 `|true` rule, disallowed `|true` on follow-up prompts, and instructed the opener never to assume what happened or claim an action succeeded.
- Updated `opener::transcript()` to render compact `[called ToolName]` / `[called ToolName (failed)]` markers in chronological order and keep them intact under `TRANSCRIPT_MESSAGE_CHARS` truncation.

## How it was found

A reported session where a confirmation and follow-up check on a pending calendar invite review were answered affirmatively by the fast opener without the main model running.

## Prevention

Added regression tests in `crates/ai/sessions/agent_inmem/inbound/src/rig_engine/test.rs` covering follow-up `|true` refusal (`follow_up_refuses_true_verdict_drops_line_and_never_cancels_main_model`), Turn-1 suffix streaming and delimiter isolation, race/timeout paths, tool-aware transcript rendering and budget truncation, and system prompt invariants.

## Prior art

- [#7812](https://github.com/macro-inc/macro/pull/7812): Hardened the opener prompt against claiming the assistant cannot see user data, relying on prompt wording rather than structural enforcement.
- [#13489](https://github.com/macro-inc/macro/pull/13489) `postmortems/2026/2026-12-03-pr13489-skip-the-fast-opening-line-in-sessions-with-their.md`: Disabled the opener for custom agents with session instructions because the opener never saw those instructions.
- [#13524](https://github.com/macro-inc/macro/pull/13524): Narrowed #13489 so Macro's own agent kept the opener even with app context instructions.
