---
pr: 4193
title: "fix(ai): resolve email via name search before searching emails (macro-1915)"
date: 2026-06-18
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/prompt/src/tool_usage.rs"
  - "rust/cloud-storage/prompt/tests/compose.rs"
severity: user-facing
source: backfilled
---

# fix(ai): resolve email via name search before searching emails (macro-1915)

[#4193](https://github.com/macro-inc/macro/pull/4193), merged 2026-06-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes **macro-1915 "Failing to find emails"**.

The AI was searching for a person's emails by their NAME, which only matches messages where that display name literally appears on an address — so most of the thread was missed.

## How it was found

_not recorded_

## Prevention

- `cargo check -p prompt -p ai_tools` passes.
- `cargo test -p ai_tools content_search_schema` passes (tool schema still validates).

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
