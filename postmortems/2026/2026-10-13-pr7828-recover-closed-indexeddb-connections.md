---
pr: 7828
title: "fix(storage): recover closed IndexedDB connections"
date: 2026-10-13
area: "storage"
crates:
  - "collaboration"
  - "web"
paths:
  - "apps/web/src/lib/persistence/recoverable-idb.test.ts"
  - "apps/web/src/lib/persistence/recoverable-idb.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/persistence/per-query-idb.test.ts"
  - "apps/web/src/lib/queries/persistence/per-query-idb.ts"
  - "apps/web/src/lib/workers/slack-import/message-store.test.ts"
  - "apps/web/src/lib/workers/slack-import/message-store.ts"
  - "bun.lock"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "packages/collaboration/package.json"
  - "packages/collaboration/src/collab/indexeddb-recovery.test.ts"
  - "packages/collaboration/src/collab/recoverable-database.ts"
  - "packages/collaboration/src/collab/snapshot-store.ts"
  - "packages/collaboration/src/collab/wal.test.ts"
  - "packages/collaboration/src/collab/wal.ts"
severity: user-facing
source: backfilled
---

# fix(storage): recover closed IndexedDB connections

[#7828](https://github.com/macro-inc/macro/pull/7828), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Recover collaboration WAL and snapshot connections. Retry interrupted WAL appends only after confirmed rollback, allow initialization to retry, report background failures, and close temporary scope-listing connections.
- Recover email draft storage, preserving revision and account fences. Report caught storage failures and recovery with current visibility/network state, without draft content.
- Share recoverable connections across per-query cache users. Preserve pending writes and prevent old generations from returning after clear/logout.
- Recover Slack import staging and paginated reads without deleting history or resetting byte limits. Fence replaced import sessions, preserve cancellation, and prevent stale cleanup from deleting another import's database.
- Add regression coverage and update browser verification guidance. Persistent storage failures still propagate; retries are bounded.

## How it was found

_not recorded_

## Prevention

- 269 tests passed across persistence, offline document context, Slack import, and email draft suites.
- Web frontend TypeScript check and `just check` passed (existing complexity warnings only).
- Real WebKit IndexedDB harness: email drafts recovered before mocked server autosave; query reads/writes/deletes/clear recovered; Slack staging and pagination retained all 300 messages without duplicates and cleaned scratch storage.
- Existing collaboration validation: 111 tests, package type checking, and WebKit/iOS simulator recovery checks, as recorded for the earlier commits.

Physical iPhone background/resume has not been tested for the new email/cache/import changes. The original user's connection-loss trigger and its relationship to the reported navigation freeze remain unconfirmed.

## Prior art

_not recorded_
