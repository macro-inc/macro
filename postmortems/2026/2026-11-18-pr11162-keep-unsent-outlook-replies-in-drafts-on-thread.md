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
source: enriched
---

# fix(email): keep unsent Outlook replies in Drafts on thread restore

[#11162](https://github.com/macro-inc/macro/pull/11162), merged 2026-11-18.

## Symptom

A refused Outlook reply could fail on retry with This draft changed in your mailbox. Cancel and resend could also move the sent copy out of Sent Items.

## Root cause

Restoring a thread after a send failure selected the reply as received mail because its waiting state had neither draft nor sent set. The provider move changed the draft's version.

## Fix

The mailbox query treats a reply awaiting delivery as an unsent draft, and its folder restore leaves it alone. Received messages still return to the inbox.

## How it was found

_not recorded_

## Prevention

`email/src/domain/mailbox/commands/test.rs`, `src/outbound/mailbox_pg/drafts/test.rs`, and `apps/web/tests/email-e2e/send-delivery.spec.ts` cover thread restore and resend.

## Prior art

None found.
