---
pr: 5078
title: "fix(teams): only set is_paying if subscription id is provided"
date: 2026-07-22
area: "teams"
crates:
  - "teams"
paths:
  - ".sqlx/query-3077b37e938c3d4c03d3a555a2bafbee6ca8ad05a9fca54736aeb6fc19409002.json"
  - "crates/teams/src/outbound/team_repo.rs"
severity: user-facing
source: enriched
---

# fix(teams): only set is_paying if subscription id is provided

[#5078](https://github.com/macro-inc/macro/pull/5078), merged 2026-07-22.

## Symptom

A newly created team could be marked as paying without a subscription ID.

## Root cause

`TeamRepositoryImpl` inserted a literal `TRUE` in the paying column.

## Fix

`team_repo.rs` binds `subscription_id.is_some()` to the paying column. Team creation now derives the flag from subscription presence.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
