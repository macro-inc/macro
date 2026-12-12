---
pr: 1163
title: "fix(search): read a Sent or Calendar search a window of threads at a time"
date: 2026-12-12
area: "search"
crates:
  - "document_storage_service"
  - "email_db_client"
  - "search_service"
paths:
  - ".sqlx/query-4c0391674934dea0a872b377271b05788bb75a448016be1383842cd0bf52d36b.json"
  - ".sqlx/query-58b8a2fb2df8b0bfe2b294270cc876936cf917e8f9c26da59fb5f64933242829.json"
  - ".sqlx/query-d055bb16488c4bb4b4f11b8b859e1b1dbd980bd73ac424f72a7188350acb8f81.json"
  - ".sqlx/query-f74a447aaa3fe6129ad5b55797d20d48b1a7cd196ae1b17f4c9459389c24b0a4.json"
  - "Cargo.lock"
  - "crates/email/email_db_client/src/threads/indexes.rs"
  - "crates/email/email_db_client/src/threads/mod.rs"
  - "crates/email/email_db_client/src/threads/sender_mail.rs"
  - "crates/email/email_db_client/src/threads/sender_mail/test.rs"
  - "crates/email/email_db_client/src/threads/set_windows.rs"
  - "crates/email/email_db_client/src/threads/set_windows/test.rs"
  - "crates/search/search_service/core/Cargo.toml"
  - "crates/search/search_service/core/src/access.rs"
  - "crates/search/search_service/core/src/access/test.rs"
  - "crates/search/search_service/core/src/content.rs"
  - "crates/search/search_service/core/src/content/test.rs"
  - "crates/search/search_service/core/src/email_search.rs"
  - "crates/search/search_service/core/src/email_search/test.rs"
  - "crates/search/search_service/core/src/lib.rs"
  - "crates/search/search_service/core/src/set_windows.rs"
  - "crates/search/search_service/core/src/set_windows/test.rs"
  - "crates/search/search_service/core/src/unified_page.rs"
  - "crates/search/search_service/core/src/unified_search.rs"
  - "crates/search/search_service/core/src/unified_search/test.rs"
  - "crates/search/search_service/inbound/src/api/search/email_correspondents/test.rs"
  - "crates/search/search_service/inbound/src/api/search/simple/simple_unified.rs"
  - "crates/search/search_service/inbound/src/api/search/simple/simple_unified/test.rs"
  - "crates/search/search_service/outbound/src/adapters.rs"
  - "crates/search/search_service/outbound/src/email_search.rs"
  - "crates/search/search_service/outbound/src/email_search/test.rs"
  - "postmortems/2026/2026-12-12-pr1163-read-a-sent-or-calendar-search-a-window-of-threads-at-a-time.md"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/api/delegated_search_test.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: written
---
# fix(search): read a Sent or Calendar search a window of threads at a time

[#1163](https://github.com/macro-inc/macro-internal/pull/1163).

## Symptom

Searching the Sent view of a very large mailbox showed an almost empty first page, after several seconds. Calendar searches of large mailboxes were slow the same way.

## Root cause

A search scoped to Sent or Calendar alone first read every thread of the view in the searched inboxes (up to 10,001) to send to OpenSearch as an allowlist. That read costs about one heap page per thread, seconds cold for the largest mailboxes. Past 10,000 threads it fell back to checking each page of hits against the view after the search, which left a handful of hits on each page. Nothing read the view's threads in an order that could stop early.

## Fix

Read the view's threads newest first by each thread's newest message, through `idx_email_threads_sent_view_latest_ts_id` (added in #1146) or `idx_email_threads_calendar_view`, a window at a time. Search those threads alone and end the page at the oldest one. No hit in a thread is newer than its newest message, so the window holds every hit above that bound and the pages match the old results and order. Every window also searches each thread newer than where it starts (a thread's older hits can lie below a later page's cursor) and each thread holding a draft without a date, which the index times by when it last indexed it. Anything a window cannot narrow keeps the previous path, and a failed window read or a set past the cap goes straight to the per-page check, without the full read.

## How it was found

Search performance work on Mail searches. Production traces of view-scoped searches showed the time going to the view's thread read before the search, and the per-page check past the cap. Plans on the production replica and on a production-sized seed measured that read against the window read.

## Prevention

`set_windows/test.rs` pages generated mailboxes both ways, windowed and with the whole view as the allowlist, for Sent and Calendar, at several sizes and page sizes. It asserts the same hits in the same order, nothing at or past a bounded page's bound, and no empty page before the end. Cases include a thread whose hits straddle later cursors and drafts without a date. An independent review found the undated-draft gap before merge, and the paging test for it fails without the fix. The unified span records each view's path and the window's rounds and size.

## Prior art

- [#1092](https://github.com/macro-inc/macro-internal/pull/1092): the same exact-bound window for a sender's mail, whose bound cursor and `ContentHits.bound` this reuses. It handled undated mail with its own clause, the case this window first missed.
- [#1128](https://github.com/macro-inc/macro-internal/pull/1128): sent a failed view read to the per-page check; that check stays the fallback here, now without the full read first when a window read fails.
- [#11065](https://github.com/macro-inc/macro/pull/11065): made Sent, Drafts and attachment filters apply in search before paging, matching the Email view's definitions; the window keeps those definitions.
