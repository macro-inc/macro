---
pr: 10481
title: "fix(email): import every message in Outlook folders, not the newest 100"
date: 2026-11-12
area: "email"
crates:
  - "email"
  - "email_api_client"
paths:
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook.rs"
  - "crates/email_api_client/src/outbound/outlook/sync.rs"
  - "crates/email_api_client/src/outbound/outlook/sync/test.rs"
  - "crates/email_api_client/src/outbound/outlook/test.rs"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
severity: user-facing
source: enriched
---

# fix(email): import every message in Outlook folders, not the newest 100

[#10481](https://github.com/macro-inc/macro/pull/10481), merged 2026-11-12.

## Symptom

Outlook initial import could report completion after importing only the newest 100 messages in a folder.

## Root cause

The Graph folder delta call passed `$top=100`, which capped the whole round. The sync stream committed the resulting delta link, so subsequent polls did not retrieve older mail.

## Fix

The Outlook transport uses `Prefer: odata.maxpagesize=100` on every delta page instead of `$top`. Checkpoints follow the complete folder listing, and mailbox sync logs the stream ID.

## How it was found

A Graph comparison on a test folder returned 100 of 250 messages with `$top` and all 250 with the page-size preference.

## Prevention

`crates/email_api_client/src/outbound/outlook/sync/test.rs` and `outbound/outlook/test.rs` cover the delta transport. `crates/email/src/outbound/mailbox_pg/progress/test.rs` checks the stream trace field.

## Prior art

None found.
