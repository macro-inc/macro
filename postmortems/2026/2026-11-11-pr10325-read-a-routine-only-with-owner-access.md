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
source: backfilled
---

# fix(routines): read a routine only with owner access

[#10325](https://github.com/macro-inc/macro/pull/10325), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

`GET /scheduled-actions/{id}` took any signed-in caller and returned the
routine's configuration, while the routine's other ID routes (run history,
code upgrades, update, enable, delete) already require an access receipt and
the routine's owner. Reading a routine now follows the same rule.

## Fix

- `get_action` in `inbound/axum_router.rs` takes a
  `ScheduledActionAccessExtractor<ViewAccessLevel>` receipt instead of a bare
  `MacroAuthorizationExtractor`.
- `ScheduledActionService::get_action` takes that receipt and reads through
  `granted_action`, the owner check run history uses. It answers like history:
  no grant gives 401, a grant without ownership gives 404, and internal callers
  acting for the owner still read the routine.
- `RoutineTemplateServiceImpl::owned_action` reuses this read instead of
  repeating the owner check.
- Tests that expected a non-owner to read a routine now expect 401 or 404, and
  a new router test checks that the detail read and history answer alike.
- `crates/scheduled_action/AGENTS.md` says reads are owner-scoped.

The routes, parameters, and documented statuses are unchanged, so the OpenAPI
spec and SDK need no regeneration.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
