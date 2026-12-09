---
pr: 11360
title: "fix(routines): start new-email routines for mail into delegated inboxes"
date: 2026-11-18
area: "routines"
crates:
  - "agent_harness_service"
  - "docs"
  - "scheduled_action"
  - "sdk"
paths:
  - ".sqlx/query-6a8b66f8a63b9aaa5ef3db2eddeac5d8327b32c59ceb125f202d2a3fb933744c.json"
  - "apps/docs/product/routines.mdx"
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/src/domain/event_runs.rs"
  - "crates/scheduled_action/src/domain/event_runs/admission.rs"
  - "crates/scheduled_action/src/domain/event_runs/admission/test.rs"
  - "crates/scheduled_action/src/domain/event_runs/test_support.rs"
  - "crates/scheduled_action/src/domain/event_trigger.rs"
  - "crates/scheduled_action/src/outbound.rs"
  - "crates/scheduled_action/src/outbound/pg_event_run_repo/test.rs"
  - "crates/scheduled_action/src/outbound/pg_inbox_delegates.rs"
  - "crates/scheduled_action/src/outbound/pg_inbox_delegates/test.rs"
  - "crates/scheduled_action/tests/event_routines.rs"
  - "docs/agent-guide/navigation.md"
  - "packages/sdk/src/entities/routines/namespace.ts"
  - "services/agent_harness_service/src/scheduling.rs"
severity: user-facing
source: enriched
---

# fix(routines): start new-email routines for mail into delegated inboxes

[#11360](https://github.com/macro-inc/macro/pull/11360), merged 2026-11-18.

## Symptom

A New email received routine did not run for mail delivered to an inbox delegated to its owner.

## Root cause

`IncomingEvent::is_for_owner` admitted only routines whose owner matched the inbox owner.

## Fix

The scheduled-action admission path resolves inbox delegates once per event and includes their matching routines. Each admitted owner still goes through the current access check.

## How it was found

Production traces showed delegated inbox mail admitting no run for the delegate.

## Prevention

`crates/scheduled_action/src/domain/event_runs/admission/test.rs`, `src/outbound/pg_inbox_delegates/test.rs`, and `tests/event_routines.rs` cover the delegated audience and access checks.

## Prior art

None found.
