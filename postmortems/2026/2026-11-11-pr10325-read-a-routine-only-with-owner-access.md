---
pr: 10325
title: "fix(routines): read a routine only with owner access"
date: 2026-11-11
area: "routines"
crates:
  - "scheduled_action"
paths:
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/src/domain/ports.rs"
  - "crates/scheduled_action/src/domain/service.rs"
  - "crates/scheduled_action/src/domain/service/test.rs"
  - "crates/scheduled_action/src/domain/templates.rs"
  - "crates/scheduled_action/src/domain/templates/test.rs"
  - "crates/scheduled_action/src/inbound/axum_router.rs"
  - "crates/scheduled_action/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(routines): read a routine only with owner access

[#10325](https://github.com/macro-inc/macro/pull/10325), merged 2026-11-11.

## Symptom

A signed-in caller could read a routine's configuration without owner access.

## Root cause

The GET route in `scheduled_action/src/inbound/axum_router.rs` extracted generic authentication instead of a routine access receipt.

## Fix

Extract a scheduled action receipt and read through `granted_action`, the owner check used by run history. Reuse that read from the template service.

## How it was found

_not recorded_

## Prevention

`crates/scheduled_action/src/domain/service/test.rs` and `src/inbound/axum_router/test.rs` cover owner, non-owner, and internal reads.

## Prior art

None found.
