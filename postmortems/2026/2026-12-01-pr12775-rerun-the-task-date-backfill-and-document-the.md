---
pr: 12775
title: "fix(routines): rerun the task date backfill and document the triggers"
date: 2026-12-01
area: "routines"
crates:
  - "docs"
  - "macro_db_client"
  - "task_date_firings"
paths:
  - "apps/docs/product/routines.mdx"
  - "crates/macro_db_client/migrations/20261201132354_backfill_task_date_firings_again.sql"
  - "crates/task_date_firings/AGENTS.md"
severity: user-facing
source: enriched
---

# fix(routines): rerun the task date backfill and document the triggers

[#12775](https://github.com/macro-inc/macro/pull/12775), merged 2026-12-01.

## Symptom

A task date set during the rollout gap could leave a routine trigger missing or scheduled at the old time.

## Root cause

The task date migration ran before the new property consumer started at the latest offset, so intervening events were skipped.

## Fix

Rerun the backfill in `20261201132354_backfill_task_date_firings_again.sql`. Skip firing rows already as new as the source and document the start and due triggers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
