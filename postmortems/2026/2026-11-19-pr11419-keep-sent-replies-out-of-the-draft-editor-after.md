---
pr: 11419
title: "fix(email): keep sent replies out of the draft editor after reload"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/lib/queries/email/local-draft-source.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/send.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/send-delivery.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): keep sent replies out of the draft editor after reload

[#11419](https://github.com/macro-inc/macro/pull/11419), merged 2026-11-19.

## Symptom

After a lost send response and reload, the thread could display the sent reply and reopen its old draft editor.

## Root cause

Reply discovery saw a local working copy under a client ID while the sent reply used a different server ID.

## Fix

Read local working copies and send reservations together in IndexedDB. In `thread-source.ts`, omit replies reserved by the outbox so only cancellation returns one to editable drafts.

## How it was found

Browser cases reproduced the stale reply editor after losing the server response.

## Prevention

Cover send reservations in `local-draft-store.test.ts` and lost responses for both providers in `apps/web/tests/email-e2e/send-delivery.spec.ts`.

## Prior art

None found.
