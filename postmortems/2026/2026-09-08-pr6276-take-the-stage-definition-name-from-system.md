---
pr: 6276
title: "fix(crm): take the stage definition name from system_properties"
date: 2026-09-08
area: "crm"
crates:
  - "crm"
  - "properties"
  - "system_properties"
paths:
  - "crates/crm/Cargo.toml"
  - "crates/crm/src/domain/stages.rs"
  - "crates/properties/src/domain/model.rs"
  - "crates/system_properties/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(crm): take the stage definition name from system_properties

[#6276](https://github.com/macro-inc/macro/pull/6276), merged 2026-09-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

#6270 re-exported it from the properties crate, which crm only pulls in
behind optional features. Builds with only `ports` broke.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
