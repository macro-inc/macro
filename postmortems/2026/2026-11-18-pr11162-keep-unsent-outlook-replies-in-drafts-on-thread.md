---
pr: 11162
title: "fix(email): keep unsent Outlook replies in Drafts on thread restore"
date: 2026-11-18
area: "email"
crates:
  - "email"
  - "web"
paths:
  - ".sqlx/query-2e15f4ac9f0400e221e6a705a53a82c78d26d1a393edb7385ef424bd198b46cc.json"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/send-delivery.spec.ts"
  - "apps/web/tests/email-e2e/send-outcome.spec.ts"
  - "crates/email/src/domain/mailbox/commands.rs"
  - "crates/email/src/domain/mailbox/commands/test.rs"
  - "crates/email/src/domain/models/mailbox_action.rs"
  - "crates/email/src/outbound/email_pg_repo/mailbox_action.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): keep unsent Outlook replies in Drafts on thread restore

[#11162](https://github.com/macro-inc/macro/pull/11162), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

In an Outlook mailbox, a reply the provider refused could not be sent again:

- **Retry send** ended in "This draft changed in your mailbox." and the reply never went out. On main this happened in 45 of 90 runs of its browser test.
- **Cancel, then Send again** ended in the same conflict. Or the reply went out, but its sent copy was moved out of Sent Items into Archive. On main this happened in 22 of 90 runs.

Sending a reply archives its thread, and a refused send restores the thread. The restore picked up the reply as well: a reply waiting to send has `is_draft = false` and `is_sent = false`, so it looked like received mail outside the Inbox. Organization then moved the provider draft into the Inbox. That move changes the draft's Outlook version, so the next send's version check found a write it did not make. When the move landed after a resend, it carried the sent copy out of Sent Items instead.

## Fix

```
send refused ─► restore thread (Archived(false))
                  targets: received message + reply still waiting to send
before: reply ─► MoveToFolder(Inbox) ─► new changeKey ─► Retry/resend: draft conflict
after:  reply reads as a draft ─► drafts never move on restore ─► no provider write
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/send-delivery.spec.ts`
- `apps/web/tests/email-e2e/send-outcome.spec.ts`

## Prior art

_not recorded_
