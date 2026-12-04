---
pr: 9300
title: "fix(ai-projections): recover recommendations stuck loading"
date: 2026-11-02
area: "ai-projections"
crates:
  - "ai_projections"
  - "fixtures"
  - "src"
paths:
  - ".sqlx/query-2139f35ae8c3363bad3251ee3274fa19fa64c46d0fcaa98f5ae6ae83d186c556.json"
  - ".sqlx/query-3aea5be9ab63b6b45e9dffc5862c0981979a0a681228c15d0ae3d733f4713b3f.json"
  - ".sqlx/query-c64ed6396b2cfe14c398da9f3ebb6479d3383948033af0992a85e494ccf5ca6a.json"
  - "crates/ai_projections/AGENTS.md"
  - "crates/ai_projections/fixtures/projection_read_barrier.sql"
  - "crates/ai_projections/src/domain/ai_projection_repo.rs"
  - "crates/ai_projections/src/lib.rs"
  - "crates/ai_projections/src/outbound/ai_projection_repo.rs"
  - "crates/ai_projections/src/outbound/ai_projection_repo/test.rs"
severity: user-facing
source: backfilled
---

# fix(ai-projections): recover recommendations stuck loading

[#9300](https://github.com/macro-inc/macro/pull/9300), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

AI recommendation panels could show loading placeholders indefinitely. When
the background job that generates a projection loses its processing claim
(the worker dies or the claim is removed), the persisted row stays in the
`loading` state and no later read starts another generation. The UI keeps
three shimmering placeholders mounted for 45 seconds at a time on every
visit. On Linux, where WebKitGTK often composites in software, those
placeholders repainted the whole window continuously and burned most of a
CPU core while the app was otherwise idle.

## Fix

```
read projection
  └─ upsert instance (locks the row)
       └─ read-committed claim check in the same transaction
            ├─ live claim (within the 15 min lease) → keep loading, unchanged
            └─ no claim / expired claim → instance becomes eligible again
                 └─ normal service lifecycle starts a new generation
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
