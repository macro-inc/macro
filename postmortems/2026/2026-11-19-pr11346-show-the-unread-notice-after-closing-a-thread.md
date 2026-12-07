---
pr: 11346
title: "fix(email): show the unread notice after closing a thread"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/thread-read-adapter.ts"
  - "apps/web/src/lib/queries/email/read-state-graphql.test.tsx"
  - "apps/web/src/lib/queries/email/read-state.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-email-read-state.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/thread.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-thread-toasts.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): show the unread notice after closing a thread

[#11346](https://github.com/macro-inc/macro/pull/11346), merged 2026-11-19.

## Symptom

Marking an inline Mail thread unread could close the view without a notice. Queued writes could also show success before committing or hide a later refusal.

## Root cause

Per-call mutation callbacks were dropped when their observer unmounted, and the flow treated queue admission as settlement.

## Fix

`thread-read-adapter.ts` registers mutation callbacks that survive closure and tracks which toggle is current. `read-state.ts` can observe the queued write's settlement before announcing the result.

## How it was found

Browser baseline runs missed the post-close notice, and controlled queued writes exposed premature success and absent failure notices.

## Prevention

`apps/web/tests/email-e2e/states-thread-toasts.spec.ts` and `read-state-graphql.test.tsx` cover closure and direct or queued outcomes.

## Prior art

None found.
