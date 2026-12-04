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
source: backfilled
---

# fix(ai_usage): price claude-opus-5-5

[#7625](https://github.com/macro-inc/macro/pull/7625), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`claude-opus-5-5` is offered in chat (`CHAT_MODELS`) and used by agent sessions, but `ai_pricing` had no row for it, so every one of its `ai_usage` rows recorded `total IS NULL` (seen on dev 2026-10-06).

This seeds it with all four rates from https://platform.claude.com/docs/en/about-claude/pricing (checked 2026-10-06):

| input | output | 5m cache write | cache read |
| --- | --- | --- | --- |
| $4 | $20 | $5 (1.25x) | $0.20 (**0.05x**, Opus 5.5 specific) |

`ON CONFLICT DO NOTHING`, like the earlier seed migrations, so a price set via `set_pricing` wins.

## How it was found

_not recorded_

## Prevention

- `cargo test -p ai_usage`: 64 passed; `seeded_pricing_is_available` now asserts the Opus 5.5 row
- Migration applied to a fresh local DB; row reads back `4 | 20 | 0.2 | 5`
- `just check`, `cargo fmt --all -- --check`, `cargo x deps --check`, `cargo x kafka-topics --check`

## Prior art

_not recorded_
