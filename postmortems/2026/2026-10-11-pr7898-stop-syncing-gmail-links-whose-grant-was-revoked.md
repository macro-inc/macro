---
pr: 7898
title: "fix(email): stop syncing Gmail links whose grant was revoked"
date: 2026-10-11
area: "email"
crates:
  - "authentication_service"
  - "email_service"
paths:
  - "services/authentication_service/src/api/internal/google_access_token.rs"
  - "services/email_service/src/pubsub/backfill/process.rs"
  - "services/email_service/src/pubsub/inbox_sync/process.rs"
  - "services/email_service/src/pubsub/inbox_sync/process/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): stop syncing Gmail links whose grant was revoked

[#7898](https://github.com/macro-inc/macro/pull/7898), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

1. `EmailServiceTokenSource` sets `email_links.needs_reauth` the first time auth-service returns 403/404. That part is edge-triggered and works.
2. The Gmail webhook (`api/gmail/webhook.rs`) enqueues a `GmailMessage` for any matching link. The inbox-sync worker (`pubsub/inbox_sync/process.rs`) checked only `is_sync_active`, never `needs_reauth`.
3. Each notification therefore runs `list_labels`, then a token fetch, then auth-service, then FusionAuth, then Google, which returns `invalid_grant`. The result is `AuthRequired`, the message is dropped as `NonRetryable`, and 5 ERROR lines are written along the way.
4. We can't stop the Gmail watch without a valid token, so skipping the work on our side is the only lever.

## Fix

When a user revokes Macro's Google access, the token source correctly flags the link with `needs_reauth` and notifies them. But nothing reads that flag. Gmail keeps sending push notifications until the mailbox's watch expires, which takes about 7 days. Every one of them runs the full inbox-sync path, fails the same way, and writes 5 ERROR lines across two services. This PR stops that work and removes two related sources of ERROR noise.

## How it was found

_not recorded_

## Prevention

- **Inbox sync, backfill, and token source tests:** `cargo test -p email_service --lib -- pubsub::inbox_sync pubsub::backfill outbound::email_api::token_source` passes 59/59, including the DB-backed `gmail_message` and `token_source` tests. They ran against a local Postgres 18 + pgvector with MacroDB migrations applied.
- **New tests:** unit tests for `should_process` are in `pubsub/inbox_sync/process/test.rs`. With the `needs_reauth` condition removed from the gate, `skips_gmail_notification_for_link_that_needs_reauth` fails, so the test catches a missing gate.
- **authentication-service:** `cargo test -p authentication_service --lib` passes 197/197.
- **Checks:** `SQLX_OFFLINE=true cargo clippy -p email_service -p authentication_service -- -D warnings` is clean, and `just check` (fmt + ast-grep code rules) is OK.


<div><a href="https://cursor.com/agents/bc-598209c9-f2ce-5f33-917a-dd5a6a8883e7?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-598209c9-f2ce-5f33-917a-dd5a6a8883e7&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
