---
pr: 5126
title: "fix(bot): team bot require team admin"
date: 2026-07-23
area: "bot"
crates:
  - "bots"
  - "web"
paths:
  - ".sqlx/query-2962547036135d2bc0b1c7c325d15964e1ec8cec583d3fe8a94dfd81c66cefca.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createChannelScopedBotRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createChannelScopedBotRequestTeamId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/bots/src/domain/models.rs"
  - "crates/bots/src/domain/ports.rs"
  - "crates/bots/src/domain/service.rs"
  - "crates/bots/src/outbound/pg_bots_repo.rs"
  - "crates/bots/src/outbound/pg_bots_repo/tests.rs"
severity: user-facing
source: backfilled
---

# fix(bot): team bot require team admin

[#5126](https://github.com/macro-inc/macro/pull/5126), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/bots/src/outbound/pg_bots_repo/tests.rs`

## Prior art

_not recorded_
