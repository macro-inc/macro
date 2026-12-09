---
pr: 13899
title: "fix(agent): replay MCP tool calls under their declared names"
date: 2026-12-04
area: "agent"
crates:
  - "agent"
paths:
  - "crates/ai/primitives/agent_loop/AGENTS.md"
  - "crates/ai/primitives/agent_loop/src/convert.rs"
  - "crates/ai/primitives/agent_loop/src/hook.rs"
  - "crates/ai/primitives/agent_loop/src/lib.rs"
  - "crates/ai/primitives/agent_loop/src/model/gemini/test.rs"
  - "crates/ai/primitives/agent_loop/src/model/gemini_replay.rs"
  - "crates/ai/primitives/agent_loop/src/model/gemini_replay/test.rs"
  - "crates/ai/primitives/agent_loop/src/model/router.rs"
  - "crates/ai/primitives/agent_loop/src/test/agent_loop/mod.rs"
  - "crates/ai/primitives/agent_loop/src/test/agent_loop/test_text_tool_calls.rs"
  - "crates/ai/primitives/agent_loop/src/test/test_convert.rs"
  - "crates/ai/primitives/agent_loop/src/text_tool_call.rs"
  - "crates/ai/primitives/agent_loop/src/text_tool_call/test.rs"
  - "crates/ai/primitives/agent_loop/src/types.rs"
  - "postmortems/2026/2026-12-04-pr13899-replay-mcp-tool-calls-under-their-declared-names.md"
severity: user-facing
source: written
---

# fix(agent): replay MCP tool calls under their declared names

[#13899](https://github.com/macro-inc/macro/pull/13899), written 2026-12-04.

## Symptom

In an Auto agent session on Gemini 4 Hydrogen, the agent answered with its own call written out (`call:default_api:ExecuteCode{acting_as:requester,source:...}`) and stopped. No code ran, and the next turn did the same.

## Root cause

`convert.rs` replayed every persisted MCP call under its bare tool name (`ExecuteCode`), while the request declares the tool as `mcp__macro_internal__ExecuteCode`. Only the signed Gemini replay path rebuilt the declared name. In this session no Gemini turn had replay state, because the opener line discards it, so all 41 earlier calls and results went to Gemini under names the request didn't declare. Gemini then called the undeclared `ExecuteCode` itself. Its API returns such a call as a text part in Gemini's own call syntax, or as a function call to a tool that doesn't exist. The agent loop ended the turn on that text.

## Fix

Replayed history names every MCP call as the turn declares it (`types::mcp_tool_name`, now shared with the signed path). As a backstop, a tool-free reply with a `call:default_api:` line is retried with feedback at most twice per run, and the stream holds those lines back. Gemini replay counts that feedback as part of the current turn, so the retry keeps its signatures.

## How it was found

The session log shows the failing turns hold only text, streamed in about 36 deltas with an `end_turn` stop, after one model call that stopped with `STOP`. The request was rebuilt from the log and replayed against Gemini. With MCP calls under their declared names it returned real calls in all 28 runs. With the bare names production actually sent, turn 4 returned the text call in 8 of 16 runs, down to the same stale `turn_id`, and turn 5 in 1 of 6. Every other run called the undeclared bare names as function calls, which the loop can't run either. The rebuild was approximate: about 202k tokens against 225k, with 3 of 11 tool schemas and no memory or integrations lines.

## Prevention

- `model/gemini/test.rs` `unsigned_mcp_history_names_the_declared_tool`: on the wire, an unsigned MCP call and its result carry the declared name.
- `test_convert.rs` `mcp_tool_call_replays_under_its_declared_name`.
- `test/agent_loop/test_text_tool_calls.rs` and `text_tool_call/test.rs` cover the backstop.
- `gemini_replay/test.rs` checks that mid-turn feedback keeps the turn signed.

## Prior art

- [#7439](https://github.com/macro-inc/macro/pull/7439): Gemini replayed a tool result's internal ID as the function name. That is the same family, history naming that doesn't match the declaration.
- [#12646](https://github.com/macro-inc/macro/pull/12646), [#13133](https://github.com/macro-inc/macro/pull/13133): Gemini signature replay. The signed path already used the declared name; this fix makes the unsigned path agree.
- [#12016](https://github.com/macro-inc/macro/pull/12016), [#9164](https://github.com/macro-inc/macro/pull/9164): retry and discard at the invalid-call hook, the pattern the backstop follows.
