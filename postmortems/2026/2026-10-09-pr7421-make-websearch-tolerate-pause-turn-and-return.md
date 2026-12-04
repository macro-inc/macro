---
pr: 7421
title: "fix(anthropic): make WebSearch tolerate pause_turn and return every search's results"
date: 2026-10-09
area: "anthropic"
crates:
  - "anthropic"
paths:
  - "crates/anthropic/src/openai/stream_response.rs"
  - "crates/anthropic/src/toolset/test.rs"
  - "crates/anthropic/src/toolset/web_search.rs"
  - "crates/anthropic/src/types/response/types.rs"
severity: user-facing
source: backfilled
---

# fix(anthropic): make WebSearch tolerate pause_turn and return every search's results

[#7421](https://github.com/macro-inc/macro/pull/7421), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

Web searches were reported failing in agent sessions. The `WebSearch` tool (used by `@macro` in-memory agent sessions, AI chat, and the MCP server) issues one Anthropic `/v1/messages` request with the `web_search_20250305` server tool and parses the full `MessageResponse`.

Two defects in that path:

1. **`pause_turn` broke the whole response.** `StopReason` spelled the variant `paus_turn`, so any response that stopped with `pause_turn` — which Anthropic documents as the normal outcome when the web-search server-tool loop hits its iteration limit (default 10) — failed to deserialize. The tool then failed with `Anthropic API error: unknown variant `pause_turn`, expected one of ... `paus_turn` ...` despite the response carrying complete search results. Any stop reason newer than the enum (`model_context_window_exceeded`, future values) failed the same way.
2. **Only the first `web_search_tool_result` block was returned.** When the server-side model ran several searches for one instruction, the others were paid for and discarded, and a first-search error hid later successes.

## Fix

- `StopReason`: fix `PauseTurn`, add `ModelContextWindowExceeded`, and add a `#[serde(other)] Unknown` fallback so an unrecognised stop reason never makes a response unparseable.
- `WebSearch::call`: fold every result block into one response (deduplicated by URL), report a search error only when no search returned results, and drop `encrypted_content` — an opaque Anthropic-only blob nothing downstream reads (frontend and other crates never touch it) that made up most of each result's size.
- Tests: `pause_turn`/unknown stop reasons end-to-end through `WebSearch::call` (fails on `main` with the exact "unknown variant" error above), result folding, and error precedence.

## How it was found

_not recorded_

## Prevention

- `cargo test -p anthropic --all-features`: 38 passed.
- `just check` and `just rust-check` pass.
- Direct probes of the Anthropic API (`claude-haiku-4-5` + `web_search_20250305`) confirmed multi-search responses (5, 8, 14 `web_search_tool_result` blocks in one response) that the old code truncated to one block.
- Local stack, in-memory `@macro` agent session, instruction asking for three searches (Rust 1.90 / Go 1.25 / Python 3.14): tool card shows **29 results**, all three languages present. Before the fix the same tool call returned 10 results from one search; the ACP output frame shrank from 37,868 bytes (10 results, with `encrypted_content`) to 5,484 bytes (29 results).

[Agent session WebSearch tool card with 29 results across three searches](https://cursor.com/agents/bc-de85ce30-19ea-47e1-ae89-68cb08f27564/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fagent-session-websearch-multi.png)

## Prior art

_not recorded_
