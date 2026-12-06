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
source: enriched
---

# fix(crm): bound activity record scans to the team scope

[#10886](https://github.com/macro-inc/macro/pull/10886), merged 2026-11-16.

## Symptom

CRM activity reads could visit contacts and companies across the whole database when statistics were stale.

## Root cause

The planner could reorder the ordinary joins ahead of the scoped company or contact lookup.

## Fix

`association.rs` and `activity_property_edges.sql` use lateral lookups with `OFFSET 0` to keep the team scope outside each records lookup. The existing visibility and property checks still run on the scoped results.

## How it was found

Synthetic query plans visited over a million contact rows in the affected reads.

## Prevention

No new regression test added.

## Prior art

None found.
