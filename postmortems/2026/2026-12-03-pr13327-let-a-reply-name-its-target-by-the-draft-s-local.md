---
pr: 13327
title: "fix(email): let a reply name its target by the draft's local id"
date: 2026-12-03
area: "email"
crates:
  - "email"
  - "email_e2e"
  - "graphql_email"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt/reply_target_handle.rs"
  - "crates/email_e2e/tests/send_attempt.rs"
  - "crates/graphql_email/src/mutation.rs"
  - "docs/architecture/email.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(email): let a reply name its target by the draft's local id

[#13327](https://github.com/macro-inc/macro/pull/13327), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A reply to your own message, written while that message was still in its undo window or being delivered, never sent. The queued sends panel showed "Send needs attention" instead. The browser holds such a reply until its target is delivered, then releases the save and the send still naming the target by the draft handle it was written under. That handle is not the server's row id. The server resolved the draft's own handle and its thread through the caller-scoped handle mapping, but used the reply target as given. So both failed with `NOT_FOUND` ("referenced email message not found"). A reply box saving its text against a message just sent from the same device hit the same refusal and lost the text.

## Fix

- `resolve_client_handles` now maps `replying_to_id` through `message_id_for_client_draft_id`, the draft-handle mapping the draft id already uses. The user draft save, the user send and send-attempt admission all run it. Held replies, offline replays and every other client land on the server's id.
- A sent message keeps its handle: sending keeps the draft's row, and the binding goes only when that row is deleted (`ON DELETE CASCADE`). So the handle still resolves after the message is delivered.
- An unmapped target is used as given, as before. A server id still works, and an unknown id, or a handle bound in another user's inbox, still fails with `MessageNotFound`. Lookups stay scoped to the caller's inboxes.
- The `replyingToId` field doc on the save and send inputs says it may be such a handle. The SDL and the web's generated GraphQL types are regenerated from it, and the architecture doc's reply-hold passage says how the held reply resolves.

What the person sees: two quick replies to your own message both send and land in the same thread as the first.

A browser-only rewrite of the target on release was rejected: it would miss replays queued before the release, and every other client would need the same fix. No web change is needed: the client already matches a delivering send by either id, so it holds the reply whichever id it carries.

## How it was found

_not recorded_

## Prevention

- Service tests on Postgres (`reply_target_handle.rs`):
  - A held reply is sent to a delivered parent named by its handle, and a draft is saved against that handle.
  - An unknown target and another user's handle are still not found.
  - The first two fail on main with `MessageNotFound`.
- An `email_e2e` scenario on Gmail and Outlook runs the composer's flow through GraphQL. It sends a mail under a client draft id, waits until it is sent, then saves and sends a reply naming the mail by that id. The reply reaches the recipient in the mail's conversation. Without the fix both providers fail on the save with `NOT_FOUND`, the error seen on dev.

## Prior art

_not recorded_
