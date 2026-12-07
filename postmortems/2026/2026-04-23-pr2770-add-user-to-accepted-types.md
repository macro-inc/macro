---
pr: 2770
title: "fix(properties/tools): add user to accepted types"
date: 2026-04-23
area: "properties/tools"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/properties/src/inbound/toolset/get_entity_properties.rs"
severity: user-facing
source: enriched
---

# fix(properties/tools): add user to accepted types

[#2770](https://github.com/macro-inc/macro/pull/2770), merged 2026-04-23.

## Symptom

The entity properties tool could not accept a user entity.

## Root cause

In `properties/src/inbound/toolset/get_entity_properties.rs`, `ToolEntityType` lacked a user variant and the conversion had no user mapping.

## Fix

Add `ToolEntityType::User` and convert it to `EntityType::User`. Refresh the cognition client's generated tool schema and types.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
