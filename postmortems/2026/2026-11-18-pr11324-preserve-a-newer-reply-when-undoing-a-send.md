---
pr: 11324
title: "fix(email): preserve a newer reply when undoing a send"
date: 2026-11-18
area: "email"
crates:
  - "email"
  - "web"
paths:
  - ".sqlx/query-9b66078c50798c2e57f3cea4ba958ffe27e89f95b7a860923218a06eb3f61a37.json"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/src/features/email-compose/primitives/undo-store.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/states-send2-undo.spec.ts"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/client_id_mapping.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt/reply_draft_identity.rs"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): preserve a newer reply when undoing a send

[#11324](https://github.com/macro-inc/macro/pull/11324), merged 2026-11-18.

## Symptom

Undoing an email send could cause a newer reply's first save to conflict and omit the notice that the newer reply was kept.

## Root cause

Reply-target lookup matched the new draft handle to the restored earlier reply and applied the restored draft's generation check.

## Fix

The email repository lets first saves adopt an unbound reply and allocates another draft when the existing reply is bound to a different working copy. `reply-composer.ts` and `undo-store.ts` preserve the newer draft and show the notice.

## How it was found

Repeated browser runs reproduced the missing notice before the fix.

## Prevention

`states-send2-undo.spec.ts`, `send-schedule.test.ts`, and `email_pg_repo/test/send_attempt/reply_draft_identity.rs` cover the undo and reply identity cases.

## Prior art

None found.
