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
source: backfilled
---

# fix(email): write a message label on Outlook through a category command

[#11288](https://github.com/macro-inc/macro/pull/11288), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

`PATCH /email/messages/labels` (the SDK's `Message.addLabel` and
`removeLabel`) queued every inbox's change for the Gmail label worker. On
an Outlook inbox that worker refuses the write because the inbox is not a
Gmail inbox, and reverts it. The route answered the label as added, the
category never reached Outlook, and Macro then took the label off again.

The e2e scenario `state_labels outlook_a_label_on_one_message_reaches_outlook`
was kept ignored for this bug. It now runs and passes. With the old code it
fails waiting for the category on the message at Outlook.

## Fix

A thread's labels already reach Outlook as a category mailbox command.
Message labels now go the same way:

```
PATCH /email/messages/labels
  └─ MessageLabelService::change
       ├─ inbox, label, messages  (unchanged lookups)
       ├─ Gmail   → stage → thread events → gmail-ops write   (unchanged)
       └─ Outlook → organization facts of each thread
                  → one MailboxAction::Category command for the
                    requested messages the inbox still holds
                  → mailbox command worker → Graph messages.update
```

The command's projection publishes the threads' changes, as it does for
thread labels, so the Outlook branch publishes no events itself.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/state_labels.rs`

## Prior art

_not recorded_
