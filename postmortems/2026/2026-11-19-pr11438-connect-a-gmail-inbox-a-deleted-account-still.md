---
pr: 11438
title: "fix(email): connect a Gmail inbox a deleted account still holds without a 500"
date: 2026-11-19
area: "email"
crates:
  - "email"
  - "email_service"
paths:
  - ".sqlx/query-1724731227ed85e5baf64d2998c94cff169fd0f01aa8230f3090ef9a1ae54db9.json"
  - ".sqlx/query-ecab95e8a775535ca3ae92845e43a24f0705a2a535dc19b261fb31fc1dfe0528.json"
  - ".sqlx/query-fda7c2421b62f86f895af14a1c64d36e1e4adc977aca1a39c18cd040a102b9c2.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox/connection/gmail.rs"
  - "crates/email/src/domain/mailbox/connection/ports.rs"
  - "crates/email/src/domain/mailbox/connection/test.rs"
  - "crates/email/src/domain/mailbox/connection/test/fixtures.rs"
  - "services/email_service/src/outbound/inbox_connection.rs"
  - "services/email_service/src/outbound/inbox_connection/links.rs"
  - "services/email_service/src/outbound/inbox_connection/test.rs"
  - "services/email_service/src/outbound/inbox_connection/transactions.rs"
severity: user-facing
source: enriched
---

# fix(email): connect a Gmail inbox a deleted account still holds without a 500

[#11438](https://github.com/macro-inc/macro/pull/11438), merged 2026-11-19.

## Symptom

Connecting Gmail could offer to share a deleted account's inbox, then fail or attach to a mailbox already being purged.

## Root cause

The connection flow acted on existing links without checking whether their owners or mailbox data were being removed.

## Fix

`connection/gmail.rs` checks link departure for sharing, delegation, and reconnect. The repository checks again under the promotion lock and returns `InboxBeingRemoved` while cleanup is pending.

## How it was found

_not recorded_

## Prevention

`crates/email/src/domain/mailbox/connection/test.rs` and `services/email_service/src/outbound/inbox_connection/test.rs` cover departing links.

## Prior art

- [#11412](https://github.com/macro-inc/macro/pull/11412): fixed the corresponding Outlook connection cases.
