---
pr: 890
title: "fix(crm): read the blocked domains again after a Trash restore"
date: 2026-12-11
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/queries/mailbox-removal.ts"
  - "apps/web/src/features/crm/queries/mailbox-removal.test.ts"
severity: user-facing
source: written
---

# fix(crm): read the blocked domains again after a Trash restore

[#890](https://github.com/macro-inc/macro-internal/pull/890).

## Symptom

**Restore all** on a deleted company lifted the domain block its deletion had added, but a **Blocked domains** list already open in CRM settings kept showing the block until the page reloaded. The same was true of a mailbox removal that archived companies with their domains.

## Root cause

Removals and restores share one refresh, `refreshAfterRemoval`. It read the CRM email settings (`crmKeys.emailPrivacy`, which holds the blocked domains) again only when a mailbox's sharing changed. A domain block can change without that: a deletion can add one, a restore lifts it or puts an archived company's back, and a removal that archives companies takes their domains out of the list. The refresh was keyed to the trigger that first needed it, not to every state the write touches.

## Fix

The refresh takes a `blocksChanged` flag next to `sharingChanged` and reads the email settings again when either is set. Every restore and every deletion set it, and so does a removal whose preview counted archived companies. The consent, policy and policy-history reads still follow `sharingChanged` alone.

## How it was found

Found in the dev walk of permanent deletion: a restore from the Trash with Blocked domains open beside it.

## Prevention

`reads the blocked domains again after a write that can lift or put back a block` in `apps/web/src/features/crm/queries/mailbox-removal.test.ts` restores, removes with an archived company and removes without one, and checks which of them invalidate the email settings. On the old refresh it fails on the restore (`expected false to be true`).

## Prior art

- [#591](https://github.com/macro-inc/macro-internal/pull/591): an archive or restore refreshed the open view of the state that triggered it and left the others stale. Same shape: refresh every state the write touches.
- [#742](https://github.com/macro-inc/macro-internal/pull/742): readers of one CRM query followed different freshness rules, so an open list went stale. Each reader of a query needs the same refresh.
