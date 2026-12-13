---
pr: 1075
title: "fix(email-focus): raise the Focus worker's database pool from 5 to 15"
date: 2026-12-11
area: "email-focus"
crates:
  - "email_focus_service"
paths:
  - "docs/runbooks/email-focus.md"
  - "postmortems/2026/2026-12-11-pr1075-raise-the-focus-worker-s-database-pool-from-5-to-15.md"
  - "services/email_focus_service/src/main.rs"
severity: user-facing
source: written
---

# fix(email-focus): raise the Focus worker's database pool from 5 to 15

[#1075](https://github.com/macro-inc/macro-internal/pull/1075).

## Symptom

For four minutes the Focus worker logged about 400 "pool timed out while
waiting for an open connection" errors. 77 backfill threads were not
classified, the hourly sweep left out 3 inboxes, and one stale-thread read
waited 30 seconds. The worker recovered without a restart.

## Root cause

New mail (16 classifications at once), backfills (2 inboxes × 8 threads), the
rollout look (16 inboxes at once) and the hourly sweep share one MacroDB pool,
which `main.rs` capped at 5 connections. When the sweep started during a
backfill, queries waited past sqlx's 30-second acquire timeout.

## Fix

The pool size is now the named constant `DB_MAX_CONNECTIONS`, raised to 15.
MacroDB peaks well below its connection limit and alert, and the worker runs
as one task, so it adds at most 10 connections (20 during a deploy). The
backfill and look concurrency stay as they are.

## How it was found

Production error logs during a rollout step, read against the backfill and
sweep schedules.

## Prevention

No test: the failure needs production load. The runbook's "Database pool
timeouts" section says what the error means and what to check before raising
the pool again, and the constant's comment lists what shares the pool.

## Prior art

None found (searched postmortems, git history of `services/email_focus_service`
and merged PRs for "pool timed out", `max_connections`, "pool", "focus").
