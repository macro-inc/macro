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
source: backfilled
---

# fix(email): sync the other contacts when an address is not a user id

[#8423](https://github.com/macro-inc/macro/pull/8423), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Inbox sync logged 112 `SqsEnqueueFailed: upsert_message: invalid user email for contacts` errors at ERROR in 7 days, 10-13 23:30Z to 10-20 23:30Z ([logs](https://us5.datadoghq.com/logs?query=service%3Aemail-service-pubsub-workers-prod%20%40error%3A%2Ainvalid%5C%20user%5C%20email%5C%20for%5C%20contacts%2A&from_ts=1791934200000&to_ts=1792539000000&live=false)). That's about 16 messages a day, and it's one of the residual EMAIL-02 error buckets at `inbox_sync/error_handlers.rs:20`.

Root cause: `handle_contacts_sync` built contact connections with `collect::<Result<Vec<_>, _>>()`. One header address that Gmail accepts but `MacroUserIdStr::try_from_email` rejects (quoted, non-ASCII or otherwise malformed) failed the whole step as a non-retryable error. The message is already stored at that point, but the `?` returns early from `upsert_message`. That skips the CRM contact jobs, the frontend inbox refresh and the new-message notification for that message, and the message is deleted from the queue. `backfill_completion_service::handle_contacts_sync` had the same pattern: one bad address would drop every contact for the link at backfill completion. It had no hits in the window.

This is the same bug class as #8413, which fixes it for attachment properties.

## Fix

- `pubsub::util::build_contact_connections` builds the owner-to-address connections and skips addresses that fail to parse. Each skip logs a WARN with the link id only, because the parse error echoes the address. This is the same approach as `build_notification_recipients` and `seed_sent_contact`.
- `inbox_sync/operations/upsert_message.rs` and `backfill_completion_service.rs` use it. Inbox sync still returns early when no connection is left.
- The backfill-completion enqueue error used to join every contact address for the link. It now reports the connection count and the link id.
- A regression test in `pubsub/util/test.rs` uses two invalid addresses next to two valid ones (one mixed-case).
- `services/email_service/AGENTS.md`: added a gotcha to skip unparseable header addresses instead of failing the step.

## How it was found

_not recorded_

## Prevention

- `cargo nextest run -p email_service --all-features`: 153 passed, including the new test.
- `cargo clippy -p email_service --all-features -- -Dwarnings -Dclippy::disallowed_methods` (as `just clippy`) is clean. `just check` is OK.

## Prior art

_not recorded_
