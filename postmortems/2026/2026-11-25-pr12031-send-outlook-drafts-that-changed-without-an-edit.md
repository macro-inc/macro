---
pr: 12031
title: "fix(email): send Outlook drafts that changed without an edit"
date: 2026-11-25
area: "email"
crates:
  - "email"
  - "email_api_client"
  - "macro_db_client"
  - "outlook_emulator"
  - "web"
paths:
  - ".sqlx/query-2185fe4a97c4728d725d5cbb2f37a54b79ae613bfc9e8f8f5e04a8f0f213c08a.json"
  - ".sqlx/query-50788ecad3906fa4a1e5d70c6908a132e7653dadc675bd666d50bb2826b02b22.json"
  - ".sqlx/query-651db3831cbf0d17e5a82f9affddf89db619a250912ace72db445127570a43b6.json"
  - ".sqlx/query-6a00ed3cdcc55ab62ccb7db626ba20f49d3de93aee9c99cbd1032811e0bc7b03.json"
  - ".sqlx/query-75fcd92e8c6fd6e3f7978396d58c47160f89e7148b66bc3da7b4602a3f680227.json"
  - ".sqlx/query-98b82df6898be8f5cdda5efb5bfc57e1a99b05d29657a089d30a8df9f2b90723.json"
  - ".sqlx/query-9ceef13ec1a3ba601feebe27bdb7b93187c96fbab10e85094a52498707424a1c.json"
  - ".sqlx/query-a4e60e43fb84d9271ca9cd276365153a3161e2169e61e3223af9e9dce9010300.json"
  - ".sqlx/query-ae44bb8b7daf06b3849613f7192bd22ef49cfb0d914ea9416877e62c249e78fd.json"
  - ".sqlx/query-c1bdfa26e0bc5c1a8ad2fa3534e220eeab2dcece7391691f2ff811d9c5350a72.json"
  - ".sqlx/query-d4c3c7f2fc0f42776cc7f6f981bf871eaf3b5bfb29e504514c89315a3a5e00f9.json"
  - ".sqlx/query-eb8d8bf762d34f9f21c05533dfc573fd8a6882372bf5e1e29b844e88f881fdec.json"
  - ".sqlx/query-f0a192f2eb8fccb8d5782425116bd24efc48f5497b8bf6fc3325a323244e3bfa.json"
  - "apps/web/src/features/email-compose/queued-send-status.test.tsx"
  - "apps/web/src/features/email-compose/queued-send-status.tsx"
  - "apps/web/tests/email-e2e/harness/states-send2.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/send.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/send-delivery.spec.ts"
  - "apps/web/tests/email-e2e/send-outcome.spec.ts"
  - "apps/web/tests/email-e2e/send-outlook-changed.spec.ts"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/drafts.rs"
  - "crates/email/src/domain/mailbox/drafts/models.rs"
  - "crates/email/src/domain/mailbox/drafts/ports.rs"
  - "crates/email/src/domain/mailbox/drafts/test.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/domain/models/mailbox_operation.rs"
  - "crates/email/src/domain/read_receipts/test.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_resolution.rs"
  - "crates/email/src/outbound/email_pg_repo/send_attempt.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt/stopped_draft.rs"
  - "crates/email/src/outbound/mailbox_pg/commands.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test/outlook_changes.rs"
  - "crates/email/src/outbound/mailbox_pg/ingest.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/domain/models/draft.rs"
  - "crates/email_api_client/src/domain/models/provider.rs"
  - "crates/email_api_client/src/outbound/outlook/drafts.rs"
  - "crates/email_api_client/src/outbound/outlook/drafts/test.rs"
  - "crates/email_api_client/src/outbound/outlook/messages.rs"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
  - "crates/macro_db_client/migrations/20261124160212_email_mailbox_draft_base_content.sql"
  - "crates/outlook_emulator/AGENTS.md"
  - "crates/outlook_emulator/src/control.rs"
  - "crates/outlook_emulator/src/test/drafts.rs"
  - "docs/agent-guide/email.md"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: backfilled
---

# fix(email): send Outlook drafts that changed without an edit

[#12031](https://github.com/macro-inc/macro/pull/12031), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Macro took any change to an Outlook draft's version for an edit by another client. It stopped the draft as a conflict, and every later send of that draft failed on the stored conflict without reaching Outlook, with only "Send failed before delivery" shown.

A draft's version also moves without an edit:

- On one mailbox, drafts changed about six seconds after each Macro write, with the content Macro wrote left in place. This was observed from stored versions and timestamps; what makes the change is unknown. Macro made no Graph write at those moments.
- An archive of a draft's conversation can move the draft while its send waits, which changes its version too.

Sends reach Outlook only when such a change misses the window between Macro's last check and the send.

## Fix

A draft now conflicts when its content was edited, or when Macro holds no baseline for its version (below). The rule is the one the attachment step already used: compare the content fingerprint of Outlook's copy with Outlook's earlier copy. It covers subject, body, recipients, From and reply-to as Graph returns them, before our sanitizer. Comparing with what Macro submitted would not work, because Outlook rewrites whitespace as it stores a body.

```
version same ─────────────────────────────► go on
version moved ─┬─ content same ───────────► go on, adopt the new version, log it
               ├─ content changed ────────► conflict: neither overwritten nor sent
               └─ nothing to compare with ► conflict, as before
```

- **Inspect, update, ready, discard** use the rule. Inspect needs the content of the last sync, which a new local revision used to discard with its checkpoint, so `email_mailbox_drafts.base_content` keeps it.
- **A write refused with 412** is read again and written at most three times. A refusal means nothing was written, and the read decides whether it was an edit.
- **Before the send**, a moved version re-checks that every file the person approved is still attached, because the fingerprint leaves attachments out.
- **Mailbox sync reading a draft back** adopts the version it read, as before, and now records the content of that version with it: the sync read asks Graph for the same fields a draft read does and digests them the same way.
- **The stored content names its version** and is compared only from that version. A process from before this change (during the deploy, or after a rollback) moves `base_version` alone, which leaves no baseline, so the draft conflicts as it does today. Macro's own folder move keeps the content and moves both. An edit Macro has already shown stays editable on top of, and a draft synced before this change gets a baseline the next time sync reads it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/queued-send-status.test.tsx`
- `apps/web/tests/email-e2e/harness/states-send2.ts`
- `apps/web/tests/email-e2e/ledger/manifest/send.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/send-delivery.spec.ts`
- `apps/web/tests/email-e2e/send-outcome.spec.ts`
- `apps/web/tests/email-e2e/send-outlook-changed.spec.ts`

## Prior art

_not recorded_
