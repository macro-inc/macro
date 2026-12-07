---
pr: 11063
title: "fix(routines): keep model rewrites from running as the owner"
date: 2026-11-17
area: "routines"
crates:
  - "scheduled_action"
paths:
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/src/domain/code_upgrade.rs"
  - "crates/scheduled_action/src/domain/code_upgrade/test.rs"
  - "crates/scheduled_action/src/domain/models.rs"
  - "crates/scheduled_action/src/domain/ports.rs"
  - "crates/scheduled_action/src/domain/service.rs"
  - "crates/scheduled_action/src/domain/service/sub_routines.rs"
  - "crates/scheduled_action/src/domain/service/test.rs"
  - "crates/scheduled_action/src/domain/service/test/admission.rs"
  - "crates/scheduled_action/src/domain/service/test/sub_routines.rs"
  - "crates/scheduled_action/src/domain/templates.rs"
  - "crates/scheduled_action/src/domain/templates/test.rs"
  - "crates/scheduled_action/src/inbound/axum_router.rs"
  - "crates/scheduled_action/src/inbound/axum_router/test.rs"
  - "crates/scheduled_action/src/inbound/template_router.rs"
severity: user-facing
source: enriched
---

# fix(routines): keep model rewrites from running as the owner

[#11063](https://github.com/macro-inc/macro/pull/11063), merged 2026-11-17.

## Symptom

An automatic routine code upgrade could execute model-rewritten steps under the owner's identity without review.

## Root cause

The SDK upgrade flow allowed the same rewrite and dry-run path for owner-identity routines as for agent routines.

## Fix

In `current_code`, pause owner-identity routines with `needs_update` when a step fails type checking. Guard against later switching model-rewritten code to owner execution.

## How it was found

_not recorded_

## Prevention

Cover upgrade and admission checks under `crates/scheduled_action/src/domain/code_upgrade/test.rs` and `service/test/admission.rs`.

## Prior art

None found.
