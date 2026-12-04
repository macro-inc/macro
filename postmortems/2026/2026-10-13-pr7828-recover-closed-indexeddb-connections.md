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
source: enriched
---

# fix(storage): recover closed IndexedDB connections

[#7828](https://github.com/macro-inc/macro/pull/7828), merged 2026-10-13.

## Symptom

Operations could repeatedly fail with IndexedDB `InvalidStateError`. In email compose, a local write failure could also prevent server autosave.

## Root cause

Cached connections could outlive their open state and be returned to future transaction callers.

## Fix

Use `RecoverableIDB` to reopen stale connections and retry transaction creation once. Integrate it into drafts, per-query caches, collaboration storage, and import staging with their existing write and cleanup fences.

## How it was found

_not recorded_

## Prevention

Add `recoverable-idb.test.ts`, draft and per-query cache tests, import staging tests, and `packages/collaboration/src/collab/indexeddb-recovery.test.ts`.

## Prior art

None found.
