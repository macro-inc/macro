---
pr: 8952
title: "fix(agent-sessions): cache the system prompt across turns and restructure it"
date: 2026-10-28
area: "agent-sessions"
crates:
  - "agent"
  - "agent_inmem"
  - "prompt"
paths:
  - "crates/agent/src/agent_loop.rs"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/model/anthropic.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/test/agent_loop/test_prompt_cache.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/outbound/rig_engine/measure_prompt_cache.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/opener.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "crates/prompt/src/about_macro.rs"
  - "crates/prompt/src/agent_session.rs"
  - "crates/prompt/src/citations.rs"
  - "crates/prompt/src/lib.rs"
  - "crates/prompt/src/mentions.rs"
  - "crates/prompt/src/pull_requests.rs"
  - "crates/prompt/src/tool_usage.rs"
  - "crates/prompt/tests/compose.rs"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(agent-sessions): cache the system prompt across turns and restructure it

[#8952](https://github.com/macro-inc/macro/pull/8952), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Agent sessions in code mode were missing Anthropic's prompt cache on every turn after the first. The SDK documentation picked for each turn was inside the shared system block, the one cached for every session. Each turn picked different documentation, so later turns reread only the tool schemas from the cache. A second miss came from tool calls: history replayed each Anthropic call as `fc_<rig internal id>` where the live request had sent `toolu_…`, so the next turn's prefix diverged at its first tool call.

Measured with `measure_prompt_cache_turns`: a real-API test, three turns of one code-mode session, SDK docs that change per turn, history replayed the way production does.

| Share of input read from cache | Before | After |
| --- | --- | --- |
| Turn 2, first call (Sonnet) | 37% | 92% |
| Turn 3, first call (Sonnet) | 36% | 89% |
| Turns 2 and 3 (Gemini 3.8 Flash) | | 90%, 89% |
| New session of a different agent | 18.4k of 43.4k tokens | 42.9k of 43.4k tokens |

The agent-session system prompt also needed a cleanup: the session preamble, tone, opener note and environment rules were scattered; the mention rules were long; About Macro said what Macro is in one sentence; and the tool-use tone rules ("text-message style, avoid formatting") contradicted "Always use Markdown".

## Fix

The system prompt now runs from most to least stable:

```
shared, cached for every agent    per session                         per turn
┌──────────────────────────────┐  ┌───────────────────────────────┐  ┌──────────┐
│ session preamble             │  │ identity                      │  │ SDK docs │
│ static Macro prompt          │  │ <session_instructions>        │  │          │
│                              │  │ <agent_session>, user memory  │  │          │
│                              │  │ model line, integrations      │  │          │
└──────────────────────────────┘  └───────────────────────────────┘  └──────────┘
```

`SystemPrompt::with_turn` holds the per-turn part. It renders after everything the agent loop appends, so a change there costs nothing before it. Gemini and OpenAI get the same parts joined, in the same order.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/agent/src/test/agent_loop/test_prompt_cache.rs`
- `crates/prompt/tests/compose.rs`

## Prior art

_not recorded_
