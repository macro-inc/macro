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
source: enriched
---

# fix(email): reopen saved replies in shared threads

[#11410](https://github.com/macro-inc/macro/pull/11410), merged 2026-11-19.

## Symptom

A reader's saved Outlook reply could disappear from the editor after reloading a shared thread.

## Root cause

The cross-inbox reply lookup identified local drafts by a missing provider ID. Outlook draft sync assigned an ID to the same live draft.

## Fix

Recognize provider-bound mailbox draft records for replies in the reader's authorized Drafts scope. Apply the shared-thread Edit check and exclude the draft's own thread from the cross-inbox lookup.

## How it was found

_not recorded_

## Prevention

Add reload coverage in `apps/web/tests/email-e2e/states-send3-shared.spec.ts` and repository cases in `email_pg_repo/test/shared_thread_reply.rs` and `draft.rs`.

## Prior art

None found.
