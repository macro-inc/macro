---
pr: 4775
title: "fix(ai): fall back to the Smart model's bare api id for unroutable model ids"
date: 2026-07-13
area: "ai"
crates:
  - "agent"
paths:
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/test/test_router.rs"
severity: user-facing
source: backfilled
---

# fix(ai): fall back to the Smart model's bare api id for unroutable model ids

[#4775](https://github.com/macro-inc/macro/pull/4775), merged 2026-07-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Unroutable model ids (bare legacy ids like `claude-opus-4-6` or `smart`, stored by automations created before dynamic model routing) now fall back to the Smart model with its bare api id on the wire, instead of a provider-qualified `anthropic/claude-opus-4-8` string that the Anthropic API 404s on.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/agent/src/test/test_router.rs`

## Prior art

_not recorded_
