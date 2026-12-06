---
pr: 13290
title: "fix(email): keep a thread brought back with Undo in Mail lists"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/email/trash-visibility.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: enriched
---

# fix(email): keep a thread brought back with Undo in Mail lists

[#13290](https://github.com/macro-inc/macro/pull/13290), merged 2026-12-03.

## Symptom

After Undo of a Trash action, Mail could briefly show a restored thread, drop it, and show it again.

## Root cause

An older server page or cache evaluation could omit the thread. A delayed realtime deletion from Trash could also erase the restored record.

## Fix

`trash-visibility.ts` holds restored threads while the mutation is pending and briefly after settlement. Cached Mail keeps a local projection that shows a held thread, and `email-restore-deletions.ts` defers stale deletion effects for rechecking.

## How it was found

Traces showed older page, deletion, and cache evaluation results arriving after the restore prediction.

## Prevention

`apps/web/src/lib/queries/email/mailbox-state.test.ts`, `src/lib/queries/soup/graphql/items.test.ts`, and `src/lib/service-clients/service-storage/email-restore-deletions.test.ts` cover restore visibility and stale updates.

## Prior art

- [#12922](https://github.com/macro-inc/macro/pull/12922): Earlier inverse hold to prevent trashed rows from briefly returning.
