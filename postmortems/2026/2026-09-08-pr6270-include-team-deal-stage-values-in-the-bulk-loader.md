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
source: enriched
---

# fix(properties): include team Deal Stage values in the bulk loader

[#6270](https://github.com/macro-inc/macro/pull/6270), merged 2026-09-08.

## Symptom

Moving a company to a custom stage could appear to revert after a board refresh.

## Root cause

The bulk property loader returned system properties and tags but omitted team-defined
Deal Stage values, so the board fell back to system Stage.

## Fix

`crates/properties/src/outbound/entity_properties_get_query.rs` also loads the viewer's
team Deal Stage. The query shares the canonical definition name with
`crates/crm/src/domain/stages.rs`.

## How it was found

The stage reset was found while testing a related CRM change.

## Prevention

`crates/properties/src/outbound/entity_properties_values_test.rs` and
`crates/properties/fixtures/team_stage.sql` cover returning the viewer's team stage
without another team's definition or unrelated properties.

## Prior art

- [#6244](https://github.com/macro-inc/macro/pull/6244): The failure surfaced while testing the related CRM change.
