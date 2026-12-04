---
pr: 11266
title: "fix(mail): take a thread trashed during its mark read out of the list"
date: 2026-11-18
area: "mail"
crates:
  - "soup_filter_cache_adapter"
  - "web"
paths:
  - "apps/web/docs/graphql-cache-testing.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/tests/email-e2e/harness/list.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/list.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ways-thread-state.spec.ts"
  - "crates/soup_filter_cache_adapter/AGENTS.md"
  - "crates/soup_filter_cache_adapter/src/mail/reconciliation.rs"
  - "crates/soup_filter_cache_adapter/src/mail/test/reconciliation.rs"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(mail): take a thread trashed during its mark read out of the list

[#11266](https://github.com/macro-inc/macro/pull/11266), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A thread moved to Trash from the open thread (`#`) could stay in the Inbox list: read, with no time, while the provider held it in Trash. It happened when a mark read of that thread was still queued as the Trash went through. Opening a thread queues `MarkEmailThreadSeen`, often twice, so pressing `#` right after opening a thread was enough. In the open-thread keys test the Trash step failed 6 and 4 times in two sets of 90 runs on main, and in none of 270 runs across this change's revisions. A new test that holds the mark read fails on main every time.

The settling mark read does not restore the thread: the cache never dropped it. Trash goes through REST (`PATCH /email/threads/<id>/state`), which the normalized cache does not see. Afterwards the app refetches the Mail first page, and the adapter uses that page as negative membership evidence: rows the page leaves out are marked incomplete. But the adapter skipped every row with a pending optimistic projection, so the queued mark read kept the trashed thread listed, and nothing reads the first page again once the mark read settles.

## Fix

A row with queued writes that the page leaves out is now invalidated when no queued write can explain the omission. The server may have applied any prefix of the queue, so the adapter replays the queue over the row's stored facts, as storage composes its shadow, and checks each state against the page's window.

```
first page leaves out row T, T has queued writes W1..Wn
  ├─ stored facts, +W1, +W1..W2, … +W1..Wn all place T in the window
  │     (e.g. queued mark reads: no prefix explains the omission;
  │      the server knows something the cache does not, a REST trash)
  │     └─► mark T Dirty: the shadow rebases to incomplete, T leaves the list,
  │         and stays out after the writes commit or roll back
  └─ some prefix takes T out of the window, the stored facts already do,
     or the replay does not end at T's stored shadow
        (e.g. an archive the server applied, its Undo still queued)
        └─► keep T's pending membership, as before
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/harness/list.ts`
- `apps/web/tests/email-e2e/ledger/manifest/list.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ways-thread-state.spec.ts`

## Prior art

_not recorded_
