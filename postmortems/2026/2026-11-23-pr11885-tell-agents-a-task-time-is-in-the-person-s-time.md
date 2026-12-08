---
pr: 11885
title: "fix(tasks): tell agents a task time is in the person's time zone"
date: 2026-11-23
area: "tasks"
crates:
  - "properties"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/properties/src/inbound/toolset/set_entity_property.rs"
  - "packages/sdk/src/entities/tasks/namespace.ts"
  - "packages/sdk/src/entities/tasks/task.ts"
severity: user-facing
source: enriched
---

# fix(tasks): tell agents a task time is in the person's time zone

[#11885](https://github.com/macro-inc/macro/pull/11885), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

The task property tool and SDK described timed dates without explicitly tying them to the person's local time.

## Fix

Update `crates/properties/src/inbound/toolset/set_entity_property.rs` and SDK task guidance to use the offset in the agent's current-time context. Tell the agent to state the zone used when the person's zone is unknown.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
