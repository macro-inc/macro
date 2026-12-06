---
pr: 8423
title: "fix(email): sync the other contacts when an address is not a user id"
date: 2026-10-22
area: "email"
crates:
  - "email_service"
paths:
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/backfill_completion_service.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
  - "services/email_service/src/pubsub/util.rs"
  - "services/email_service/src/pubsub/util/test.rs"
severity: user-facing
source: enriched
---

# fix(email): sync the other contacts when an address is not a user id

[#8423](https://github.com/macro-inc/macro/pull/8423), merged 2026-10-22.

## Symptom

Inbox sync logged failures for a message's contact updates when a header address could not be parsed.

## Root cause

`handle_contacts_sync` collected parsed addresses into a single result, so one invalid address discarded all valid connections.

## Fix

Share `build_contact_connections` between sync and backfill. Skip individual invalid addresses with a warning that omits the address, and enqueue the valid connections.

## How it was found

Inbox sync logged 112 invalid-address contact enqueue errors in seven days.

## Prevention

Added malformed-address coverage in `services/email_service/src/pubsub/util/test.rs`.

## Prior art

- [#4950](https://github.com/macro-inc/macro/pull/4950): Introduced explicit contact connection edges for email sync and backfill.
