---
pr: 11455
title: "fix(email): recheck deleted Outlook folders' mail once, not every round"
date: 2026-11-19
area: "email"
crates:
  - "email"
  - "email_api_client"
  - "outlook_emulator"
paths:
  - ".sqlx/query-5625d5181864fedd9a5f1584f7a826d800085f451371bb4cc8cde529c3397c55.json"
  - ".sqlx/query-62eaf84e86ac60bdf3ad19efcc4f3a0a95194f7301342d4a76f623d933ed3bee.json"
  - ".sqlx/query-6f8cf44e825a9d63b59ca194d9273877528b65f8b64e9384893a2597a511e70e.json"
  - ".sqlx/query-faf7fd6f14ccfd44bc84057954a6605b148593bc47e3ba56239fa083d8c23ca5.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/test/outlook_import.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
  - "crates/email_api_client/src/outbound/outlook/transport/test.rs"
  - "crates/outlook_emulator/AGENTS.md"
  - "crates/outlook_emulator/src/control.rs"
  - "crates/outlook_emulator/src/lib.rs"
  - "crates/outlook_emulator/src/mailbox.rs"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: enriched
---

# fix(email): recheck deleted Outlook folders' mail once, not every round

[#11455](https://github.com/macro-inc/macro/pull/11455), merged 2026-11-19.

## Symptom

Outlook folder discovery repeatedly rechecked messages from deleted folders, including reads Graph had already refused or reported gone.

## Root cause

`commit_catalog_lease` selected every previously deleted folder on every discovery pass, re-enqueuing the same messages and reviving abandoned work.

## Fix

`catalog.rs` queues reconciliation only for folders newly deleted or moved into or out of Deleted Items during the current discovery. It leaves completed and abandoned work alone on later rounds without a folder change.

## How it was found

Production traces tied repeated live message 403s to reconciliation rather than initial folder import.

## Prevention

`crates/email/src/outbound/mailbox_pg/test/outlook_import.rs` adds a regression for deleted-folder mail being checked once even when Graph refuses it.

## Prior art

- [#10107](https://github.com/macro-inc/macro/pull/10107): Added the limit on unrecoverable per-message Outlook retries.
