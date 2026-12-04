---
pr: 7912
title: "fix(call): compile the team-memory helper only with the ports feature"
date: 2026-10-12
area: "call"
crates:
  - "call"
paths:
  - "crates/call/src/domain/models.rs"
severity: user-facing
source: enriched
---

# fix(call): compile the team-memory helper only with the ports feature

[#7912](https://github.com/macro-inc/macro/pull/7912), merged 2026-10-12.

## Symptom

A build of the `call` crate without default features failed when CI treated warnings as errors.

## Root cause

`permitted_team_memory_intent` was compiled unconditionally, but every caller required the `ports` feature.

## Fix

Gate `permitted_team_memory_intent` on `ports` in `crates/call/src/domain/models.rs`. Featureless builds no longer compile the unused helper.

## How it was found

The PR body includes the CI dead-code diagnostic.

## Prevention

No new regression test added.

## Prior art

None found.
