---
pr: 10886
title: "fix(crm): bound activity record scans to the team scope"
date: 2026-11-16
area: "crm"
crates:
  - "crm"
paths:
  - ".sqlx/query-94e900cf7f0f05c5979f7b58eab85e83d9c583578cfe949a26b9937e1d1fd167.json"
  - ".sqlx/query-aef78184142658cbed9d369fdc00f3824ab6308408a9e469b06f229bb9a83e0f.json"
  - "crates/crm/src/outbound/companies_repo/activity_property_edges.sql"
  - "crates/crm/src/outbound/companies_repo/association.rs"
severity: user-facing
source: backfilled
---

# fix(crm): bound activity record scans to the team scope

[#10886](https://github.com/macro-inc/macro/pull/10886), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Two CRM activity reads can scan every team's contacts when companies hold many contacts or planner statistics lag behind imports. On a synthetic 1.1-million-contact dataset, the activity scope read visits roughly 1.2 million contact rows including its company-less arm; the property-edge read visits 1.1 million contacts and 110,000 companies with stale statistics.

## Fix

Use the existing `CROSS JOIN LATERAL (... OFFSET 0)` convention to keep the scope outside each record lookup. The activity query probes contacts by company before applying the existing team and visibility predicates. The property-edge query probes both companies and contacts from its scope, then applies its existing visibility and property-index probes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
