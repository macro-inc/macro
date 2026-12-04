---
pr: 11571
title: "fix(email): read Gmail filters that omit criteria or action"
date: 2026-11-20
area: "email"
crates:
  - "email_api_client"
  - "gmail_client"
  - "models_email"
paths:
  - "Cargo.lock"
  - "crates/email_api_client/src/outbound/gmail/blocklist.rs"
  - "crates/email_api_client/src/outbound/gmail/test/blocklist.rs"
  - "crates/email_api_client/src/outbound/gmail/test/fixtures/filters_without_criteria_or_action.json"
  - "crates/gmail_client/AGENTS.md"
  - "crates/gmail_client/Cargo.toml"
  - "crates/gmail_client/src/error.rs"
  - "crates/gmail_client/src/error/test.rs"
  - "crates/gmail_client/src/filters.rs"
  - "crates/gmail_client/src/filters/test.rs"
  - "crates/gmail_client/src/lib.rs"
  - "crates/models_email/src/gmail/filters.rs"
severity: user-facing
source: backfilled
---

# fix(email): read Gmail filters that omit criteria or action

[#11571](https://github.com/macro-inc/macro/pull/11571), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Blocking or unblocking a sender failed permanently for some Gmail inboxes, because Gmail's filter list failed to decode. Gmail's schema makes every field of a filter optional, but `models_email`'s `Filter` required `criteria` and `action`. One listed filter that omits either one failed the whole `users.settings.filters.list` decode. Block, unblock and the blocked-sender list all start by reading that list, so all three failed for those inboxes on every attempt.

Here is what those inboxes saw:

- **Block and unblock** answered 200, because the API only queues the change. The mailbox settings worker then failed it every time and retried it every 10 minutes, so the filter never reached Gmail (block) and was never removed (unblock).
- **Settings → Email** listed each stuck change under the inbox as "Block <address>: Waiting to retry. Check that this inbox is connected and the change is allowed in your mailbox." That line stayed indefinitely, because every retry failed the same way.
- **The blocked-sender list** (`GET /email/contacts/blocked`, the SDK's `listBlockedSenders`; the web app has no view of it) answered 500 with the decode error.

The log said only "Gmail API response decode error: error decoding response body". reqwest's error drops serde's message, so nothing named the field that broke.

## Fix

- Missing `criteria` or `action` now decode as empty. An empty filter has no `from` and adds no `TRASH`, so the blocklist never takes it for a block filter.
- Gmail decode failures now name the JSON path and the kind of problem, for example ``missing field `action` at filter[0]``. serde's own message is never shown, because it quotes the offending value. This is how the Outlook transport's `read_json` already works.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
