---
pr: 10501
title: "fix(auth): let team cleanup's constructor take its eight clients"
date: 2026-11-12
area: "auth"
crates:
  - "authentication_service"
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/src/service/test.rs"
  - "services/authentication_service/src/outbound/team_owned_entity_cleanup.rs"
  - "services/authentication_service/src/outbound/team_owned_entity_cleanup/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): let team cleanup's constructor take its eight clients

[#10501](https://github.com/macro-inc/macro/pull/10501), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

`main` fails `Cloud Storage / check`: clippy's `too_many_arguments` (8/7) fires on `TeamOwnedEntityCleanup::new` since it gained a computers client, so every PR that merges `main` fails CI.

## Fix

Expect the lint on that constructor with a reason (`#[expect(..., reason)]`, per CS-41).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
