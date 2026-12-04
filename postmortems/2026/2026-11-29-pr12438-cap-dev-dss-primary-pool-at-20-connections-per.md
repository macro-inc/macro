---
pr: 12438
title: "fix(documents): cap dev DSS primary pool at 20 connections per task"
date: 2026-11-29
area: "documents"
crates:
  - "document_storage_service"
paths:
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/db_pools.rs"
  - "services/document_storage_service/src/db_pools/test.rs"
severity: user-facing
source: backfilled
---

# fix(documents): cap dev DSS primary pool at 20 connections per task

[#12438](https://github.com/macro-inc/macro/pull/12438), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

Dev DSS gave every task a primary pool of 25–100 connections, double
production's 10–50, while the dev primary (`macro-db-dev`) is a
`db.t4g.large` with 8 GiB that every dev service shares.

DSS runs 1–3 tasks in dev (`desiredCount` 1, autoscaling 1–3) and ECS's
default rolling deployment (200% maximum) starts a replacement for each task
before stopping the old one, so up to 6 tasks overlap:

| Dev primary sessions from DSS | 1 task | 3 tasks | 6 tasks (rolling) |
| --- | --- | --- | --- |
| Before: min 25 (always open) | 25 | 75 | 150 |
| Before: max 100 | 100 | 300 | 600 |
| After: min 2 | 2 | 6 | 12 |
| After: max 20 | 20 | 60 | 120 |
| Email follow-up lock pool (unchanged, lazy, max 16) | 16 | 48 | 96 |

On Nov 23–24 the dev primary reached 330–435+ sessions. It crash-recovered
twice, and at 23:30 UTC on Nov 24 it ran out of memory (0 MB free, 1.72 GB of
swap). The read replica's replication then failed, and the WAL it held back
(72 GiB) filled the primary's storage.

The other long-running dev services add their own pools to that instance
(per task, dev max): email 10, email pub/sub workers 30, authentication 25,
notification 25, contacts 25, search processing 25 + 10 + 10, connection
gateway 20, WhatsApp session 20, calendar 10, Slack import 12, plus small
worker and Lambda pools. DSS's old ceiling alone exceeded what the instance
held before it swapped.

## Fix

- `primary_limits(Environment::Develop)` is now `(2, 20)`, the same as dev's
  readonly pool, with the task-count math beside it in the style of
  `readonly_limits`.
- 20 per task is still above production's per-vCPU share (50 per 2-vCPU task
  is 25 per vCPU; a dev task has 0.5 vCPU) and leaves room for the
  connections DSS keeps for LISTEN (`external_chat`, `released_attachments`).
  A min of 2 stops each idle dev task holding 25 sessions open.
- Production and local limits are unchanged.
- Tests pin the dev and production limits.
- The service guide's pool paragraph now covers both dev pools and the
  separate email follow-up lock pool (`followup_lock_capacity`, 16 a dev
  task), which this PR leaves as it is.

The deployment that ships this overlaps old 100-connection tasks with new
20-connection ones: 120 main-pool sessions at dev's usual 1 task, 360 if
autoscaling had reached 3. Later deployments stay within the table above.
Dev deployments fail at their migration step until the dev primary has
storage again, so this ships only after that.

If dev DSS ever queues for connections, `db.client.connection.wait_time`
(`pool.name=primary`) shows it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
