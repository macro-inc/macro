---
pr: 8809
title: "fix(email): gate each page of Gmail history and contacts on its own"
date: 2026-10-31
area: "email"
crates:
  - "email_api_client"
  - "gmail_client"
paths:
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/domain/models/changes.rs"
  - "crates/email_api_client/src/domain/models/mailbox.rs"
  - "crates/email_api_client/src/domain/models/mod.rs"
  - "crates/email_api_client/src/domain/ports.rs"
  - "crates/email_api_client/src/domain/service/contacts.rs"
  - "crates/email_api_client/src/domain/service/contacts/test.rs"
  - "crates/email_api_client/src/domain/service/sync.rs"
  - "crates/email_api_client/src/domain/service/sync/test.rs"
  - "crates/email_api_client/src/domain/service/test_support.rs"
  - "crates/email_api_client/src/outbound/gmail/contacts.rs"
  - "crates/email_api_client/src/outbound/gmail/convert/history.rs"
  - "crates/email_api_client/src/outbound/gmail/convert/history/test.rs"
  - "crates/email_api_client/src/outbound/gmail/convert/mod.rs"
  - "crates/email_api_client/src/outbound/gmail/sync.rs"
  - "crates/email_api_client/src/outbound/gmail/test/contacts.rs"
  - "crates/email_api_client/src/outbound/gmail/test/sync.rs"
  - "crates/gmail_client/AGENTS.md"
  - "crates/gmail_client/src/contacts.rs"
  - "crates/gmail_client/src/contacts/test.rs"
  - "crates/gmail_client/src/history.rs"
  - "crates/gmail_client/src/history/test.rs"
  - "crates/gmail_client/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(email): gate each page of Gmail history and contacts on its own

[#8809](https://github.com/macro-inc/macro/pull/8809), merged 2026-10-31.

## Symptom

Paginated Gmail history and contacts reads could continue through a mailbox cooldown and undercount requests against quota.

## Root cause

The adapter looped over every page under a single permit from the mailbox request gate.

## Fix

Expose page-level ports and move the loops to the email API client service. Each page obtains a permit and checks cooldown, and a refused page fails the read.

## How it was found

Review of the earlier quota gate identified the adapter-internal loops.

## Prevention

Added or updated service pagination cases in `email_api_client/src/domain/service/contacts/test.rs` and `sync/test.rs`, along with Gmail adapter paging tests.

## Prior art

- [#8772](https://github.com/macro-inc/macro/pull/8772): Added the mailbox gate that this change applies to each page.
