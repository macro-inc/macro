---
pr: 12043
title: "fix(email): show made labels only to readers who manage the inbox"
date: 2026-11-24
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-49e0e176c6cf3e11ba7391b8ba1d28696a28c3e749825c2f87ca586459da015d.json"
  - ".sqlx/query-4fe1556d8ff81b45edd5b601b067f127844e51933d24c2c69d40339fee0dac08.json"
  - "crates/email/AGENTS.md"
  - "crates/email/fixtures/email_label_readers.sql"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/domain/service/followup.rs"
  - "crates/email/src/domain/service/previews.rs"
  - "crates/email/src/domain/service/send_attempt.rs"
  - "crates/email/src/domain/service/thread.rs"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/message.rs"
  - "crates/email/src/outbound/email_pg_repo/preview.rs"
  - "crates/email/src/outbound/email_pg_repo/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/test/folders.rs"
  - "crates/email/src/outbound/email_pg_repo/test/label_readers.rs"
  - "crates/email/src/outbound/email_pg_repo/test/labels.rs"
  - "crates/email/src/outbound/email_pg_repo/test/message.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_archive.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_unread.rs"
  - "crates/email/src/outbound/mailbox_pg/commands/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): show made labels only to readers who manage the inbox

[#12043](https://github.com/macro-inc/macro/pull/12043), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Gmail labels and Outlook categories that people make are theirs. The two reads behind a thread's and a message's labels went by id and never asked who was reading, so a thread opened through a share, a folder, a channel or a CRM Team view showed its reader every label its owner had made. That reached email rows, opened threads, message pages, live pushes, mutation replies, the REST thread route and the agent's read-email tool. A new test on two shared threads (one shared directly, one through a folder) fails on main for all seven reads it makes.

## Fix

**Approach.** `labels_by_thread_ids` and `labels_by_message_ids` take the reader. They return a made label only when it belongs to an inbox the reader owns (`email_links.macro_id`) or manages (`macro_user_links.primary_macro_id`). System labels (Inbox, Unread, Spam, Trash, the Gmail categories) are message state the app reads, so every reader still gets them. A bot, a signed-out reader or an internal receipt gets system labels alone.

**Who the reader is.** Receipt reads (threads, latest messages for GraphQL) use the receipt's signed-in person. A batch of receipts uses that person only when every receipt is theirs. Row reads, drafts, sends, follow-ups and mark-read pass the person they already authorize.

**Query shape.** The id-bounded read is unchanged. It sits in a subquery fenced with `OFFSET 0`, and the reader condition is applied to its rows, so the planner can't check every label against the reader first. On a Postgres 14 seed (9M message labels, one inbox of 300k threads with 400 made labels), 500 threads take 14 to 15 ms and 200 messages take about 2 ms, both before and after, custom and generic plans.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
