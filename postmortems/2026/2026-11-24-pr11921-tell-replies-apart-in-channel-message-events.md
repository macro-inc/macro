---
pr: 11921
title: "fix(routines): tell replies apart in channel message events"
date: 2026-11-24
area: "routines"
crates:
  - "agent_harness_service"
  - "routine_program"
  - "scheduled_action"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/routine_program/AGENTS.md"
  - "crates/routine_program/src/code_steps.md"
  - "crates/routine_program/src/contract.rs"
  - "crates/scheduled_action/src/outbound/event_content.rs"
  - "crates/scheduled_action/src/outbound/event_content/test.rs"
  - "services/agent_harness_service/src/routine_code/test.rs"
severity: user-facing
source: enriched
---

# fix(routines): tell replies apart in channel message events

[#11921](https://github.com/macro-inc/macro/pull/11921), merged 2026-11-24.

## Symptom

A routine intended to act on new top-level channel posts could skip every message.

## Root cause

`message_json` filled `thread_id` with a root ID for every message, including the top-level post itself. The drafter could interpret its presence as meaning a reply.

## Fix

`event_content.rs` adds `is_reply` and `root_id` while retaining the legacy `thread_id` field. `routine_program/src/contract.rs` types the message in `STEP_CONTEXT` so checking catches invented field names.

## How it was found

A drafted routine instructed to ignore replies failed to create a task for a top-level post.

## Prevention

`crates/scheduled_action/src/outbound/event_content/test.rs` and `services/agent_harness_service/src/routine_code/test.rs` cover the payload and routine contract.

## Prior art

None found.
