---
pr: 862
title: "fix(crm): stop the CRM Trash purge before the poller's Lambda deadline"
date: 2026-12-11
area: "crm"
crates:
  - "crm_outbound"
  - "deleted_item_poller"
paths:
  - "crates/databases/crm/outbound/Cargo.toml"
  - "crates/databases/crm/outbound/src/companies_repo/test/helpers.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/trash_purge.rs"
  - "crates/databases/crm/outbound/src/crm_trash.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-11-pr862-stop-the-crm-trash-purge-before-the-poller-s-lambda-deadline.md"
  - "services/deleted_item_poller_service/src/handler.rs"
severity: internal
source: written
---

# fix(crm): stop the CRM Trash purge before the poller's Lambda deadline

[#862](https://github.com/macro-inc/macro-internal/pull/862).

## Symptom

None seen yet: no CRM Trash removal has expired in production. A run of slow removals could have kept the deleted-item poller's Lambda past its 120 s timeout, killing the documents purge running beside it.

## Root cause

The poller runs every purge together under one Lambda timeout, and only the documents purge stopped at a margin before the deadline. [#859](https://github.com/macro-inc/macro-internal/pull/859) made each CRM removal several statements of up to 15 s each, up to 20 removals per run, with no deadline.

## Fix

`CrmTrashPurge::purge_expired` takes a stop time. It starts no removal at or after it, and bounds the removal in flight by the time left. When that runs out it waits for the cancelled statement, within its lock and statement timeouts, and rolls the transaction back before returning, so the next run retries the removal. Dropping the transaction instead would only queue its rollback, which sqlx sends from a spawned task that a frozen Lambda may never run, leaving the pipelines locked until the next invocation or the idle-in-transaction timeout. The poller passes its deadline less the documents purge's 30 s margin and logs each run's counts.

## How it was found

Reviewing the poller while tracking #859's deploy: its handlers share one timeout, and only one of them had a deadline.

## Prevention

`crates/databases/crm/outbound/src/companies_repo/test/trash_purge.rs` checks that a purge past its stop time starts nothing, and that a removal blocked on a pipeline entry when the stop time comes is left whole for the next run, with the pipeline and its table unlocked by the time the purge returns. Both fail without the fix, and the second also fails if the transaction is only dropped or rolled back without draining the cancelled statement first.

## Prior art

- [#10942](https://github.com/macro-inc/macro/pull/10942): the documents purge outgrew one run's budget and now stops before the Lambda deadline; the CRM purge uses the same margin.
- [#859](https://github.com/macro-inc/macro-internal/pull/859): the per-removal purge this bounds.
