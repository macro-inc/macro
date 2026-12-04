---
pr: 9283
title: "fix(email-search): drop discarded drafts from email search results"
date: 2026-11-01
area: "email-search"
crates:
  - "email_db_client"
paths:
  - ".sqlx/query-d47de9234302e9f1e022748731c4bc4400c9aa390e0e020f8674c63861917e7e.json"
  - ".sqlx/query-e3effaf90fa2b1bf1dc615ce0c74c1afc8d0e6774e71862ee0d39b5381647308.json"
  - "crates/email_db_client/src/user_history.rs"
  - "crates/email_db_client/src/user_history/test.rs"
severity: user-facing
source: backfilled
---

# fix(email-search): drop discarded drafts from email search results

[#9283](https://github.com/macro-inc/macro/pull/9283), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

After a user discarded an Outlook draft, the draft still came up in email search, and clicking the result opened the "Whoops! It doesn't look like a file exists at this link" page.

Discarding an Outlook draft keeps its message row as a `provider_missing` tombstone. The thread view and the thread lookup behind it already hide those rows, so a thread whose only message is the discarded draft opens as not found. Search keeps an email hit only when `get_thread_summary_info` returns its thread, and that query still counted the tombstone. So the hit stayed in results and led to a 404. The same tombstone also kept a thread with a discarded reply draft marked as a draft in search. Gmail deletes discarded drafts outright, so it was not affected.

## Fix

- `email_db_client::user_history::get_thread_summary_info` skips tombstoned drafts (`is_draft AND provider_missing`) in its latest-message, earliest-message and `is_draft` reads. This is the predicate the thread view already uses (`email_pg_repo/thread.rs`, `messages/get_parsed.rs`). A thread holding only a discarded draft is now dropped from search results. A thread with a discarded reply stays listed and no longer reads as a draft.
- Adds one regression test to the existing `user_history` tests, and regenerates the `.sqlx` entry for the changed query.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
