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
source: backfilled
---

# fix(email): gate each page of Gmail history and contacts on its own

[#8809](https://github.com/macro-inc/macro/pull/8809), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

Follow-up to #8772, which gates every Gmail request per mailbox. Its review (finding 2) found that history and the two People contact lists looped over pages inside `gmail_client`, so one request-gate permit covered every page of a read. In-flight concurrency stayed capped, because the pages run one after another, but:

- pages after the first weren't charged to the mailbox's quota window;
- they didn't check the mailbox's cooldown, so a read kept calling Gmail through a pause another caller had set after a 429;
- a loop longer than the 90 s permit lease could let one extra request in.

A sync that falls behind a bulk action reads several history pages in a row (500 records per page), which is exactly when the mailbox is under pressure.

## Fix

```
before:  service ── one permit ──► adapter ──► gmail_client: page 1, page 2, … page n

after:   service ─┬─ permit ──► adapter ──► gmail_client: page 1
                  ├─ permit ──► adapter ──► gmail_client: page 2   (each: window charge,
                  └─ permit ──► adapter ──► gmail_client: page n    cooldown check)
          merge pages ──► same ChangeBatch / ContactList as before
```

This mirrors Outlook's page-based `FolderChangeReader`: the adapter returns one page and the domain service drives the loop.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_api_client/src/domain/service/test_support.rs`

## Prior art

_not recorded_
