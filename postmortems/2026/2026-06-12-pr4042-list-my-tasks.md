---
pr: 4042
title: "fix(ai): list my tasks"
date: 2026-06-12
area: "ai"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/soup/src/inbound/toolset/list_entities.rs"
  - "rust/cloud-storage/soup/src/inbound/toolset/test.rs"
severity: user-facing
source: enriched
---

# fix(ai): list my tasks

[#4042](https://github.com/macro-inc/macro/pull/4042), merged 2026-06-12.

## Symptom

_not recorded_

## Root cause

The `list_entities` tool schema omitted guidance on when to use it for workspace tasks and how tasks are represented.

## Fix

Update `list_entities.rs` to prefer workspace task lookup for unqualified task requests. Explain that tasks are returned as document items and which task filters to use.

## How it was found

_not recorded_

## Prevention

Added tool-schema and assigned/completed task filter tests in `soup/src/inbound/toolset/test.rs`.

## Prior art

- [#3773](https://github.com/macro-inc/macro/pull/3773): Adjusted the tool description to steer another class of workspace queries.
