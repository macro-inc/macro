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
source: backfilled
---

# fix(email): keep iOS drafts when WebKit aborts IndexedDB writes

[#8209](https://github.com/macro-inc/macro/pull/8209), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

On iOS, local email draft saves fail with "Unable to save draft on this device" (17 users) and "Draft storage transaction aborted" (11 users), in PostHog issues [01a1374f](https://us.posthog.com/project/299018/error-tracking/01a1374f-0312-7442-9a17-8a688070b13f) and [01a1410a](https://us.posthog.com/project/299018/error-tracking/01a1410a-27f2-7730-9434-675745e3b5f0). Both messages are the store's fallbacks for a null `tx.error`. Sampled events show bursts of several failed transactions within the same few milliseconds on iOS 18.

WKWebView aborts IndexedDB transactions that have already started when the app is backgrounded or its storage process is suspended. Pending requests fail before `tx.error` is set, and then the transaction aborts. #7828 recovered only connections that were already closed when a transaction was *created*. A transaction interrupted after it started was rejected, and nothing retried it until the next keystroke. If the user then closed the composer, its cleanup skipped the save and dismissed the warning, so the last edit was lost without notice.

## Fix

```
draft store op ──► RecoverableIDB.run(stores, mode, body)
                     │ begin tx (reopen if the connection is stale)
                     │ body(tx, finish)
                     ├─ complete ───────────────► resolve(value)
                     ├─ aborted and interrupted (Abort/Unknown/InvalidState/
                     │  TransactionInactive or null error)
                     │      └─ drop connection, onConnectionLost, rerun body (≤3 attempts)
                     └─ other error / body throws ─► reject, no replay
```

An aborted transaction commits nothing, so running the body again is safe once it re-reads its state. The one ambiguous case is a commit that lands before the page sees the abort. `save` covers it with a per-call `writeId`: a replay that finds its own write returns that draft and doesn't hit the revision fence.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-autosave.test.ts`
- `apps/web/src/lib/persistence/recoverable-idb.test.ts`
- `apps/web/src/lib/queries/email/local-draft-store.test.ts`

## Prior art

_not recorded_
