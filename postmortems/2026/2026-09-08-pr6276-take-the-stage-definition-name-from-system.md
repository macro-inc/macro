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
source: enriched
---

# fix(crm): take the stage definition name from system_properties

[#6276](https://github.com/macro-inc/macro/pull/6276), merged 2026-09-08.

## Symptom

The CRM crate failed to build with only its `ports` feature.

## Root cause

`crates/crm/src/domain/stages.rs` imported `CRM_TEAM_STAGE_DEFINITION_NAME` from the optional `properties` crate.

## Fix

Move the constant to `crates/system_properties/src/lib.rs` and make that crate a regular CRM dependency. Re-export the same value from both CRM and properties.

## How it was found

A build using only `ports` exposed the missing dependency.

## Prevention

No new regression test added.

## Prior art

- [#6270](https://github.com/macro-inc/macro/pull/6270): Introduced the re-export that depended on the optional crate.
