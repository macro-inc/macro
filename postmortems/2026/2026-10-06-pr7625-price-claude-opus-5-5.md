---
pr: 7625
title: "fix(ai_usage): price claude-opus-5-5"
date: 2026-10-06
area: "ai_usage"
crates:
  - "ai_usage"
  - "macro_db_client"
paths:
  - "crates/ai_usage/src/outbound/pg_usage_repo/test.rs"
  - "crates/macro_db_client/migrations/20261006165207_seed_claude_opus_5_5_pricing.sql"
severity: user-facing
source: enriched
---

# fix(ai_usage): price claude-opus-5-5

[#7625](https://github.com/macro-inc/macro/pull/7625), merged 2026-10-06.

## Symptom

Usage rows for `claude-opus-5-5` recorded null totals.

## Root cause

Chat and agent sessions could use the model, but it had no row in `ai_pricing`.

## Fix

Seed its input, output, cache-read and cache-write rates in `20261006165207_seed_claude_opus_5_5_pricing.sql`. Keep any already configured row through conflict handling.

## How it was found

The PR body records null totals for this model in development.

## Prevention

Extend `seeded_pricing_is_available` in `crates/ai_usage/src/outbound/pg_usage_repo/test.rs` to assert the seeded rates.

## Prior art

None found.
