---
pr: 11288
title: "fix(email): write a message label on Outlook through a category command"
date: 2026-11-18
area: "email"
crates:
  - "email"
  - "email_e2e"
  - "email_service"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/message_labels.rs"
  - "crates/email/src/domain/message_labels/test.rs"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/coverage/waivers.toml"
  - "crates/email_e2e/tests/state_labels.rs"
  - "services/email_service/src/api/context.rs"
  - "services/email_service/src/api/email/messages/labels.rs"
  - "services/email_service/src/composition/api.rs"
  - "services/email_service/src/outbound/message_labels.rs"
  - "services/email_service/src/outbound/message_labels/test.rs"
severity: user-facing
source: enriched
---

# fix(email): write a message label on Outlook through a category command

[#11288](https://github.com/macro-inc/macro/pull/11288), merged 2026-11-18.

## Symptom

Adding a label to an Outlook message could initially report success, then remove the label without updating Outlook.

## Root cause

The message label endpoint queued Outlook changes for the Gmail worker, which refused and reverted them.

## Fix

Route an Outlook message batch to the category mailbox command path in `email/src/domain/message_labels.rs`. Keep Gmail label writes on the existing worker.

## How it was found

The Outlook label end-to-end scenario previously timed out waiting for the category.

## Prevention

Reenabled the Outlook scenario in `email_e2e/tests/state_labels.rs` and added domain coverage in `email/src/domain/message_labels/test.rs`.

## Prior art

None found.
