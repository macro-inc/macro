---
pr: 927
title: "fix [properties-be] - disable organization-shared properties in property definitions list"
date: 2026-01-12
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/properties_service/src/api/properties/definitions/list.rs"
severity: user-facing
source: enriched
---

# fix [properties-be] - disable organization-shared properties in property definitions list

[#927](https://github.com/macro-inc/macro/pull/927), merged 2026-01-12.

## Symptom

The property definitions list included organization-shared properties.

## Root cause

`list_properties` used the organization ID when handling organization and all scopes.

## Fix

`properties/definitions/list.rs` disables organization-property selection. The all scope still includes user and system definitions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
