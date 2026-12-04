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
source: backfilled
---

# fix(email): preserve a newer reply when undoing a send

[#11324](https://github.com/macro-inc/macro/pull/11324), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

If a second reply started during the undo window reached the service after
Undo, its first save could conflict with the restored earlier draft. The
composer also skipped the notice that the newer reply was kept.

The save carried a fresh handle. Reply-target lookup selected the restored
draft and applied its generation check to the newer working copy.

| Browser revision | Failed at the notice assertion | Passed | Interrupted by Chromium crashes |
| --- | ---: | ---: | ---: |
| Main, `616f3d087b1` | 94 | 0 | 2 |
| Revised fix, `cd723efb1bf` | 0 | 96 | 0 |

Both fresh attempts after the main batch’s Chromium crashes failed at the
notice assertion. The video records an additional run.

## Fix

- Resolve existing handles and let first saves adopt an unbound reply.
  Allocate a new draft when the existing reply already belongs to another
  working copy. Reusing a draft still requires its current generation.
- Let durable Undo notify the mounted composer when it holds newer reply
  content. The send journal owns restoration of the earlier draft.
- Promote the browser regression for a newer reply whose first save lands after
  Undo. It checks the notice, both stored drafts, and the composer after reload.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/send-schedule.test.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/states-send2-undo.spec.ts`

## Prior art

_not recorded_
