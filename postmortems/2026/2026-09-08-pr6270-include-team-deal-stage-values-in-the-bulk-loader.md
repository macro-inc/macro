---
pr: 6270
title: "fix(properties): include team Deal Stage values in the bulk loader"
date: 2026-09-08
area: "properties"
crates:
  - "crm"
  - "properties"
  - "soup"
paths:
  - ".sqlx/query-9d1892f8bb8ba65131fa035ffe3e79f932f8668dd7dce998e2a885bcaf0d8bbf.json"
  - ".sqlx/query-b68293cb0a18d2274fade4859e0ddcaf7352f2c8e7409d8eb3565cdeabb4fe6a.json"
  - "crates/crm/src/domain/stages.rs"
  - "crates/properties/fixtures/team_stage.sql"
  - "crates/properties/src/domain/model.rs"
  - "crates/properties/src/lib.rs"
  - "crates/properties/src/outbound/entity_properties_get_query.rs"
  - "crates/properties/src/outbound/entity_properties_values_test.rs"
  - "crates/soup/src/outbound/pg_soup_repo.rs"
severity: user-facing
source: backfilled
---

# fix(properties): include team Deal Stage values in the bulk loader

[#6270](https://github.com/macro-inc/macro/pull/6270), merged 2026-09-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

CRM Stage moves on a customized team were lost on refresh. The property loader behind soup and search only returned system properties and tags, so values on the team's Deal Stage definition never reached the board and the company cards fell back to the old system Stage.

The loader now also returns the viewer's team Deal Stage definition.

Found while testing #6244 which would be unblocked by this.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/properties/src/outbound/entity_properties_values_test.rs`

## Prior art

_not recorded_
