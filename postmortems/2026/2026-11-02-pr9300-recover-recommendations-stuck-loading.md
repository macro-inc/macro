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
source: enriched
---

# fix(ai-projections): recover recommendations stuck loading

[#9300](https://github.com/macro-inc/macro/pull/9300), merged 2026-11-02.

## Symptom

An AI recommendation panel could keep showing loading placeholders after the projection worker stopped.

## Root cause

A lost or expired processing claim left the projection row in loading, which later reads did not restart.

## Fix

Recover abandoned loading instances as cold in the projection repository so demand can trigger generation again. Lock the instance before rechecking the shared processing claim to preserve active work.

## How it was found

_not recorded_

## Prevention

Added recovery and concurrent-claim cases in `ai_projections/src/outbound/ai_projection_repo/test.rs` and `fixtures/projection_read_barrier.sql`.

## Prior art

None found.
