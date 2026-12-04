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
source: backfilled
---

# fix(routines): rerun the task date backfill and document the triggers

[#12775](https://github.com/macro-inc/macro/pull/12775), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

The release that added the "Task is due" and "Task starts" routine triggers backfilled task dates in its migration, before its consumer of property events was running. The consumer starts at the latest offset. A date set or moved between that backfill and the consumer joining therefore has no row, or an outdated one, and won't fire on time. The triggers also show on dev and in previews, and the customer docs don't describe them yet.

## Fix

- **`20261201132354_backfill_task_date_firings_again`** runs the first backfill's statement again, with one change: it skips dates whose row is already as new as the property (`NOT EXISTS ... set_at >= updated_at`).
  - The first statement left those rows to the `ON CONFLICT` filter instead. `ON CONFLICT DO UPDATE` locks every row it meets until the transaction commits, including rows its filter doesn't update.
  - The sweep claims with `SKIP LOCKED`, but reads its next wake without locking. A locked due row would keep every agent harness instance sweeping with nothing to claim until the migration commits.
  - With the anti-join, the migration writes, and so locks, only dates set or moved in that window.
- **Whole-day dates already fired today.** One can be written again, because its 9:00 is up to 10 hours after the stored instant. The sweep drops it once it is more than 30 minutes late. Within those 30 minutes, the same firing id is admitted again. Routine runs are keyed by routine and event id (`scheduled_action_event_run`, `ON CONFLICT DO NOTHING`), so no routine runs twice.
- **Customer docs** (`apps/docs/product/routines.mdx`) describe the two triggers under Tasks:
  - When they run, and that whole-day dates run at 9:00 in **Your time zone** from **Settings → Calendar**.
  - When they don't run: a moved date runs at its new time only, and a cleared date, a task completed, canceled or deleted by then, or a date already past when it is set doesn't run.
  - That dates set by agents and other routines still run them.
  - The triggers stay behind `enable-task-date-triggers` in production. The page describes them before that rollout because they already show on dev and in previews.
- **`crates/task_date_firings/AGENTS.md`** notes the second backfill, and that row locks on due rows make the sweep spin.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
