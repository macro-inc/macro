---
pr: 8209
title: "fix(email): keep iOS drafts when WebKit aborts IndexedDB writes"
date: 2026-10-23
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-autosave.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-autosave.ts"
  - "apps/web/src/features/email-compose/primitives/draft-save-notice.ts"
  - "apps/web/src/lib/persistence/recoverable-idb.test.ts"
  - "apps/web/src/lib/persistence/recoverable-idb.ts"
  - "apps/web/src/lib/queries/email/email-send-journal.ts"
  - "apps/web/src/lib/queries/email/email-send-restoration.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
  - "rules/ast-grep/ts-indexeddb-through-recoverable-idb.yml"
severity: user-facing
source: enriched
---

# fix(email): keep iOS drafts when WebKit aborts IndexedDB writes

[#8209](https://github.com/macro-inc/macro/pull/8209), merged 2026-10-23.

## Symptom

Local email draft saves could fail on iOS when the app went into the background, risking loss of the last edit when the composer closed.

## Root cause

WKWebView aborted active IndexedDB transactions. The storage retry handled only failures creating a transaction, and autosave did not retain the failed snapshot for cleanup.

## Fix

Add transaction recovery to `lib/persistence/recoverable-idb.ts` and run email draft and send-journal operations through it. Retain failed draft snapshots in `draft-autosave.ts` so a later save can recover them.

## How it was found

Error tracking showed bursts of aborted draft transactions on iOS.

## Prevention

Add regressions in `recoverable-idb.test.ts`, `local-draft-store.test.ts`, `draft-autosave.test.ts`, and `compose-persistence.test.ts`. Update the IndexedDB ast-grep rule.

## Prior art

- [#7828](https://github.com/macro-inc/macro/pull/7828): Recovered stale IndexedDB connections when starting a transaction.
