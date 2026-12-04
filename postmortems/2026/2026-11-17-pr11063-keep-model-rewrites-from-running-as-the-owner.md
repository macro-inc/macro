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
source: backfilled
---

# fix(routines): keep model rewrites from running as the owner

[#11063](https://github.com/macro-inc/macro/pull/11063), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

When a routine's code stops type-checking against a new SDK, a code upgrade has a model rewrite the failing steps, dry-runs the first one, saves it, and the routine's next run executes it, with no owner review. For a routine set to write as its owner (`dangerously_operate_as_user`), that puts unreviewed, model-written code under the owner's own name, with no agent badge, whether the routine wrote as the owner when it was rewritten or was switched to that identity afterwards.

## Fix

- In `current_code`, a failing step of an owner-identity routine is not rewritten or dry-run. The upgrade is claimed as before (once per routine and SDK) and recorded as `needs_update` with no proposal. The run fails with a reason naming the step and its first type error, and later runs of the paused routine give the same reason.
- **The routine is disabled**, by the same `needs_update` that pauses a routine whose rewrite fails its checks today. Its sub-routines pause with it and resume when the owner switches it back on. The startup sweep goes through `current_code`, so at deploy time an owner-identity routine is paused instead of rewritten.
- A routine that writes as its owner can't be saved (409 `UnreviewedRewrite`) while any of its code steps still holds code a saved rewrite wrote, however many releases ago. The rewritten steps are the ones whose code differs from the task they rewrote. This is checked on every save, not only the one that switches identity. Changing that code lifts it; renaming, reordering or editing other steps doesn't.
- Only a person makes a routine write as them. The create, template-activation, suggestion and update routes pass a `Requester`: `Program` for a credential signed for an agent or a routine run, the code-execution mark, a bot, or an internal caller. Every create checks it in `create`. A program can't create an owner-identity routine or sub-routine; switch a routine to that identity; change an owner-identity routine's task (code, knobs, agent steps) or trigger; or switch one on, by update or `/enabled` (403 `OwnerIdentityNeedsPerson`). Switching a parent on leaves its owner-identity sub-routines off. A program may still rename, describe or switch off such a routine.
- The routines agent tools call over the internal key, so they are a program: an agent can no longer create a routine set to write as its owner, even when asked to. The person turns that on in the app.
- Routines that write as Macro still upgrade as before.

"Changing the code" stands in for review: an agent that edits the code and switches the identity in one update gets past it, as it can already write owner-identity code today.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
