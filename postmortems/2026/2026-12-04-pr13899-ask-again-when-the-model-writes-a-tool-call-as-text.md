---
pr: 13899
title: "fix(agent): ask again when the model writes a tool call as text"
date: 2026-12-04
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/lib.rs"
  - "crates/agent/src/model/gemini_replay.rs"
  - "crates/agent/src/model/gemini_replay/test.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/test/agent_loop/mod.rs"
  - "crates/agent/src/test/agent_loop/test_text_tool_calls.rs"
  - "crates/agent/src/text_tool_call.rs"
  - "crates/agent/src/text_tool_call/test.rs"
  - "postmortems/2026/2026-12-04-pr13899-ask-again-when-the-model-writes-a-tool-call-as-text.md"
severity: user-facing
source: written
---

# fix(agent): ask again when the model writes a tool call as text

[#13899](https://github.com/macro-inc/macro/pull/13899), merged 2026-12-04.

## Symptom

In an Auto agent session, the agent answered with its own call written out (`call:default_api:ExecuteCode{acting_as:requester,source:...}`) and stopped. No code ran, and the next turn did the same.

## Root cause

Gemini (Auto's model for simple prompts) sometimes writes a function call as plain text in its internal syntax instead of a function-call part. The agent loop ends a turn on any reply that calls no tool, so it streamed that text as the answer and ran nothing. In that session every Gemini turn also replayed its tool history unsigned, because the opener line discards replay state, which is a likely trigger.

## Fix

`StreamBridge::handle_model_turn_finished` retries a tool-free reply that has a `call:default_api:` line, with feedback telling the model to call the tool, at most twice per run (`src/text_tool_call.rs`). The stream holds back any line that could start such a call, so the retried text never reaches the reader. After two retries the reply stands as before. A reply rig throws away for an unloaded tool resets the hold too, and Gemini replay treats the feedback message as part of the current turn, so the retry keeps its signatures.

## How it was found

The session's folded transcript: the turns that failed hold only text with an `end_turn` stop. Production logs for the session show no provider or tool error, and "Gemini history replays unsigned" with `signed_turns: 0` at the start of every Gemini turn.

## Prevention

`test/agent_loop/test_text_tool_calls.rs` replays the session's reply shape, streamed in pieces: the text call is retried, the real call runs, and the call text never reaches the stream. It also covers the retry budget and ordinary replies. `text_tool_call/test.rs` covers the line holding. Another loop test covers a call written as text right after an abandoned reply. `gemini_replay/test.rs` checks that a turn with mid-turn feedback still restores every signature.

## Prior art

- [#12016](https://github.com/macro-inc/macro/pull/12016): a retried reply's announced calls close with `ToolCallDropped`. It is the same retry-and-discard idea, at the invalid-call hook.
- [#9164](https://github.com/macro-inc/macro/pull/9164): the bridge owns the invalid-call retry budget. This fix keeps its own budget the same way.
- [#13133](https://github.com/macro-inc/macro/pull/13133), [#12646](https://github.com/macro-inc/macro/pull/12646): Gemini signature replay. Unsigned replayed history degrades Gemini, and this session's history was unsigned throughout.
