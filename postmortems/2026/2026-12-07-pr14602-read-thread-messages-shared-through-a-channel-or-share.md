---
pr: 14602
title: "fix(email): read thread messages shared through a channel or share"
date: 2026-12-07
area: "email"
crates:
  - "email_core"
  - "email_service"
paths:
  - "crates/email/email/core/src/message_reads.rs"
  - "crates/email/email/core/src/message_reads/test.rs"
  - "services/email_service/src/api/email/threads/get.rs"
  - "services/email_service/src/outbound.rs"
  - "services/email_service/src/outbound/shared_thread_reads.rs"
severity: user-facing
source: written
---

# fix(email): read thread messages shared through a channel or share

[#14602](https://github.com/macro-inc/macro/pull/14602), merged 2026-12-07.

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
`SharedThreadReads` port. The email service's adapter looks up the caller's
view access on the thread the same way the thread route does and reads the page
through `EmailService::get_thread_parsed`, which hides the owner's drafts from
anyone but the owner.

## How it was found

User report; reproduced with the SDK on a channel-shared thread: thread detail
loaded with `comment` access, `messages()` returned 401.

## Prevention

Unit tests in `message_reads/test.rs` cover the grant fallback, a failing
grant lookup, and that own-inbox reads never consult the grant.

## Prior art

- [#5898](https://github.com/macro-inc/macro/pull/5898): direct loads left out shared email threads; same class, a read path scoped to own inboxes.
- [#8179](https://github.com/macro-inc/macro/pull/8179): the GraphQL thread lookup missed CRM-shared threads until it read through view receipts.
