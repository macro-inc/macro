---
pr: 6095
title: "fix(email): send iOS push only for Signal-tab mail"
date: 2026-09-02
area: "email"
crates:
  - "email_service"
paths:
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): send iOS push only for Signal-tab mail

[#6095](https://github.com/macro-inc/macro/pull/6095), merged 2026-09-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Staff lock-screen APNS for `new_email` was firing for every inbox message. It now fires only when the thread is on the **Signal** tab (inbox + importance + not shared).

- Signal mail: staff still get inbox/websocket **and** APNS
- Other inbox mail: staff still get the in-app row (dogfood), no lock-screen alert
- Customers stay websocket-only and Signal-only, unchanged

## How it was found

_not recorded_

## Prevention

- [x] `cargo test -p email_service -- upsert_message::test` — 21 passed
- [x] `cargo clippy -p email_service --tests` — clean
- [ ] On a registered iOS device as `@macro.com`, confirm a Signal email still pushes and a Noise/inbox email does not



<div><a href="https://cursor.com/agents/bc-19f1a309-c72a-4d76-aead-4f3c202be525?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-19f1a309-c72a-4d76-aead-4f3c202be525&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
