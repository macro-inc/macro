---
pr: 14602
title: "fix(email): read thread messages shared through a channel or share"
date: 2026-12-07
area: "email"
crates:
  - "email_core"
  - "email_outbound"
  - "email_service"
paths:
  - "crates/email/email/core/src/message_reads.rs"
  - "crates/email/email/core/src/message_reads/test.rs"
  - "services/email_service/src/api/email/threads/get.rs"
  - "crates/email/email/core/src/message_reads/granted.rs"
  - "crates/email/email/outbound/src/email_pg_repo/test/shared_thread_reply.rs"
severity: user-facing
source: written
---

# fix(email): read thread messages shared through a channel or share

[#14602](https://github.com/macro-inc/macro/pull/14602), not yet merged.

## Symptom

An agent reading an email thread through the SDK got 401 from
`EmailThread.messages()`, although its user could open the same thread in the
app, where it had been posted in a channel.

## Root cause

`GET /email/threads/{id}/messages` (`MessageReadService::thread_messages`)
kept only messages whose inbox is one of the caller's own or delegated inboxes
and returned 401 when none matched. It never consulted the entity-access grants
(direct shares, channel shares, teams, projects) that `GET /email/threads/{id}`,
the route the app uses, checks.

## Fix

When a page has none of the caller's inbox messages, `thread_messages` asks a
`SharedThreadReads` port. `GrantedThreadReads` mints the caller's view receipt
for the thread the way the thread route does and reads the page through
`EmailService::get_thread_parsed`, which hides the owner's drafts from anyone
but the owner. `GET /email/messages/{id}` (a single message by id) still allows
only the caller's own inboxes; reading a thread no longer needs it.

## How it was found

User report; reproduced with the SDK on a channel-shared thread: thread detail
loaded with `comment` access, `messages()` returned 401.

## Prevention

Unit tests in `message_reads/test.rs` cover the grant fallback, a failing
grant lookup, and that own-inbox reads never consult the grant. A database test
(`granted_thread_reads_return_shared_pages_without_drafts`) runs the real grant
check and read: a viewer the thread is shared with gets its message without the
owner's drafts, and a stranger gets nothing.

## Prior art

- [#5898](https://github.com/macro-inc/macro/pull/5898): direct loads left out shared email threads; same class, a read path scoped to own inboxes.
- [#8179](https://github.com/macro-inc/macro/pull/8179): the GraphQL thread lookup missed CRM-shared threads until it read through view receipts.
