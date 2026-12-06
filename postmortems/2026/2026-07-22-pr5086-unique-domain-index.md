---
pr: 5086
title: "fix(teams): unique domain index"
date: 2026-07-22
area: "teams"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20260722164812_add_unique_team_auto_join_domain_index.sql"
severity: user-facing
source: enriched
---

# fix(teams): unique domain index

[#5086](https://github.com/macro-inc/macro/pull/5086), merged 2026-07-22.

## Symptom

_not recorded_

## Root cause

`team_auto_join_domain_idx` supported lookup but did not enforce uniqueness for non-null domains.

## Fix

`20260722164812_add_unique_team_auto_join_domain_index.sql` replaces the old index with a unique partial index on `team.auto_join_domain`. A non-null domain can belong to at most one team.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
