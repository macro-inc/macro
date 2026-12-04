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
source: enriched
---

# fix(anthropic): make WebSearch tolerate pause_turn and return every search's results

[#7421](https://github.com/macro-inc/macro/pull/7421), merged 2026-10-09.

## Symptom

WebSearch could fail with an unknown `pause_turn` variant even when the provider returned results. When several searches ran, only the first result block was used.

## Root cause

`StopReason` misspelled `PauseTurn` and lacked a fallback for newer values. `WebSearch::call` consumed only the first web search result block.

## Fix

The Anthropic response types recognize `PauseTurn` and `ModelContextWindowExceeded` and accept unknown stop reasons. `toolset/web_search.rs` folds all result blocks and deduplicates results by URL.

## How it was found

Web search failures were reported in agent sessions, and the provider response exposed the stop reason deserialization error.

## Prevention

`crates/anthropic/src/toolset/test.rs` adds coverage for stop reasons and folding results from multiple search blocks.

## Prior art

None found.
