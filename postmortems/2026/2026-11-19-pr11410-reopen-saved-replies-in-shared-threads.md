---
pr: 11410
title: "fix(email): reopen saved replies in shared threads"
date: 2026-11-19
area: "email"
crates:
  - "email"
  - "web"
paths:
  - ".sqlx/query-f858fc4256c8b864a974bdbbfc20156d5e87a350964e92c9330cea73e08415eb.json"
  - "apps/web/tests/email-e2e/ledger/manifest/thread.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-send3-shared.spec.ts"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/service/thread.rs"
  - "crates/email/src/outbound/email_pg_repo/test/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/test/shared_thread_reply.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email): reopen saved replies in shared threads

[#11410](https://github.com/macro-inc/macro/pull/11410), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A reader can save a reply in Drafts and lose the editor when they reload the thread shared with them.

The reply lookup used a missing provider ID to identify Macro drafts. Gmail saves this reply in Macro without creating a provider draft in this flow, so the ID stays unset. Outlook creates a provider copy during draft sync and assigns an ID to the same live draft.

## Fix

- Reopen the reader’s saved reply in a thread shared at Edit when the reply belongs to their Drafts scope.
- Recognize the existing mailbox draft record after Outlook sync. Exclude the draft’s own thread from the cross-inbox lookup so the same draft appears once in either thread.
- Wait for the Outlook draft’s provider ID in the reload regression, and verify the saved reply with a fresh thread read.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/ledger/manifest/thread.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/states-send3-shared.spec.ts`

## Prior art

_not recorded_
