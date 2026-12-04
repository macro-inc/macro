---
pr: 11597
title: "fix(email): time out connect and reauth writes on a busy inbox"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
paths:
  - "crates/email/src/domain/mailbox/initialization.rs"
  - "crates/email_db_client/src/links/update.rs"
  - "crates/email_db_client/src/links/update/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api/email/init.rs"
  - "services/email_service/src/api/email/init/test.rs"
  - "services/email_service/src/outbound.rs"
  - "services/email_service/src/outbound/inbox_connection/test.rs"
  - "services/email_service/src/outbound/inbox_connection/transactions.rs"
  - "services/email_service/src/outbound/link_lock.rs"
  - "services/email_service/src/outbound/mailbox_init.rs"
  - "services/email_service/src/outbound/mailbox_init/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): time out connect and reauth writes on a busy inbox

[#11597](https://github.com/macro-inc/macro/pull/11597), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

#11492 and #11566 gave the mailbox workers' and the user writes' transactions a 5 s `lock_timeout`. Connecting an inbox and recording a Gmail grant's health still write the inbox's `email_links` row with no limit. A CRM contact population share-locks that row for its whole transaction, so these requests waited as long as the population ran, each holding a pooled connection:
- a connect request;
- a Gmail call whose grant was just revoked, which marks the inbox for re-authorization inline.

## Fix

- **A bounded wait.** `outbound::link_lock::begin` opens a transaction with `SET LOCAL lock_timeout = '5s'`, as the earlier `begin` helpers do. The Gmail connect transactions (`delegate`, `bootstrap`, `create`, `promote`) and Outlook initialization use it. The timeout covers their entitlement and identity advisory locks too.
- **Outlook's pre-check.** `inspect` ran its `FOR UPDATE OF l` snapshot as an autocommit statement on a pooled connection, where `SET LOCAL` would do nothing. It now runs in a timeout transaction. `commit` repeats the snapshot under the lock, so the pre-check's lock only needs to last for its own statement.
- **No share lock here.** Every one of these writes changes the link row (promotion, reconnect upserts, the grant fields, the reauth flag), so each needs the exclusive lock.
- **A retryable error.** A lock timeout is `InitializationError::Contended` ("the inbox is busy; retry"). `/email/init` answers it 503, not 409, because the web client reads every 409 from that route as a sharing conflict. A busy 409 would have opened "Share this inbox?" with an empty address, and its Share button retries with `force_share`.
- **Token health.** `set_link_needs_reauth` and `clear_link_needs_reauth` run in a timeout transaction. Their callers already log and swallow a failure. So the Gmail call now goes on after at most 5 s, and the next token fetch writes the flag again. The healthy-to-reauth notification is still sent exactly once: `set_link_needs_reauth` decides the transition in the same statement as its row lock, so a timed-out attempt reports none and the next one reports it once.
- **One write keeps waiting.** `set_credential_owner` re-homes a shared inbox's link to the FusionAuth user Google's grant was just moved to. The domain retries it 3 times, 200–400 ms apart, then only logs. If it gave up after 5 s, a population running for minutes would use up those retries and leave the inbox's token fetches failing until it is re-homed by hand. Today it waits and then succeeds.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
