---
pr: 252
title: "fix(email): allow draft reply on threads in additional inboxes"
date: 2026-12-08
area: "email"
crates:
  - "email_core"
  - "email_outbound"
paths:
  - ".sqlx/query-120e4a83184128008c2e682efc043fce468ff13a8f05168a2cd6d393cec90743.json"
  - ".sqlx/query-95c6dc1ce9ec9ad52d5643be46de90b460298ee95c0d2fb21da2a60f4fbbd5b4.json"
  - ".sqlx/query-c2b8732cbb5e147526e32eafa228088efff3dc1608f13c90a23958d385391603.json"
  - ".sqlx/query-e7c6f3006f09c99fd0d080fc3facd12a6c37ec8b579f013653a4b4820e3c2280.json"
  - "crates/email/email/core/src/draft_reply.rs"
  - "crates/email/email/core/src/draft_reply/test.rs"
  - "crates/email/email/core/src/service/reply_draft.rs"
  - "crates/email/email/outbound/src/draft_reply_pg.rs"
  - "crates/email/email/outbound/src/draft_reply_pg/test.rs"
severity: user-facing
source: written
---

# fix(email): allow draft reply on threads in additional inboxes

[#252](https://github.com/macro-inc/macro-internal/pull/252).

## Symptom

In Mail, clicking Draft reply on a thread in an additional inbox failed with `404 {"error":"thread not found","code":"thread_not_found"}` even though the UI offered the control.

## Root cause

`DraftReplyPg::owned_thread` (`crates/email/email/outbound/src/draft_reply_pg.rs`) filtered strictly on `email_links.macro_id = $2`, and `EmailServiceImpl::save_macro_reply_draft` (`crates/email/email/core/src/service/reply_draft.rs`) additionally filtered `inboxes_for_macro_id` on `link.macro_id == *owner`. An additional inbox's `email_links` row belongs to the secondary Macro user and reaches the signed-in primary through `macro_user_links.primary_macro_id`, so both checks rejected it.

## Fix

`DraftReplyPg::owned_thread` now accepts threads whose link belongs to the caller directly or via `macro_user_links.primary_macro_id` using a `LEFT JOIN LATERAL (... LIMIT 1)` probe on `macro_user_links_link_primary_idx` inside a `REPEATABLE READ, READ ONLY` transaction, keeping shared threads and other users' inboxes excluded. `DraftReplyPg::origins` applies the same ownership check so detached inboxes stop returning origin metadata. `EmailServiceImpl::save_macro_reply_draft` now resolves the target inbox from `inboxes_for_macro_id` by `draft.link_id`, matching normal draft saves.

## How it was found

User report of a 404 `thread_not_found` error from `POST /email/threads/{thread_id}/draft-reply` on a thread in an additional inbox, confirmed by traces and code inspection.

## Prevention

Added Postgres-backed regression tests in `crates/email/email/outbound/src/draft_reply_pg/test.rs` covering click and rewrite on a Gmail additional inbox, click and mailbox draft snapshot on an Outlook additional inbox, revocation of origins and draft requests after detaching the additional inbox, and `ThreadNotFound` refusal on shared threads, other users' inboxes, and additional inboxes attached to a different primary, plus a unit test in `crates/email/email/core/src/draft_reply/test.rs`.

## Prior art

- [#8055](https://github.com/macro-inc/macro/pull/8055) `postmortems/2026/2026-10-14-pr8055-resolve-email-invitations-for-linked-inboxes.md`: Calendar invitation resolution checked only direct link ownership and omitted `macro_user_links` access for linked inboxes.
- [#3788](https://github.com/macro-inc/macro/pull/3788) `postmortems/2026/2026-06-05-pr3788-notify-delegated-primaries-of-new-emails-in.md`: New-mail notifications addressed only `email_links.macro_id` and missed primaries linked via `macro_user_links`.
- [#11501](https://github.com/macro-inc/macro/pull/11501): Focus enrollment checked only the inbox's direct owner until `macro_user_links` primaries were included.
- Pattern: Email features frequently check `email_links.macro_id = $user` alone and forget `macro_user_links.primary_macro_id` for additional/linked inboxes.
