---
pr: 1128
title: "fix(search): check each page of hits when a mail view's threads can't be read"
date: 2026-12-12
area: "search"
crates:
  - "email_db_client"
  - "search_service"
paths:
  - "crates/email/email_db_client/src/threads/search_filters/test.rs"
  - "crates/search/search_service/core/src/access.rs"
  - "crates/search/search_service/core/src/email_search.rs"
  - "crates/search/search_service/core/src/email_search/test.rs"
  - "crates/search/search_service/core/src/unified_search.rs"
  - "crates/search/search_service/inbound/src/api/search/simple/simple_unified.rs"
  - "crates/search/search_service/inbound/src/api/search/simple/simple_unified/test.rs"
  - "postmortems/2026/2026-12-12-pr1128-check-each-page-of-hits-when-a-mail-views-threads-cant-be-read.md"
severity: user-facing
source: written
---
# fix(search): check each page of hits when a mail view's threads can't be read

[#1128](https://github.com/macro-inc/macro-internal/pull/1128).

## Symptom

Searches scoped to a Mail view failed with an error after about 5 seconds instead of returning results. This covered `in:sent`, `-in:sent`, `in:drafts`, `in:calendar` and the API's view filter. Most failures came from scheduled agent searches, and some from people searching in the app.

## Root cause

Before searching, the unified search reads the view's threads in the caller's inboxes (up to 10,001) to send them to OpenSearch as an allowlist. That read walks a partial index on `email_threads` and fetches about one heap page per thread, because the table's rows change too often for the visibility map to spare those fetches. On a cold cache it takes seconds for mailboxes with thousands of sent threads. When it reached its 5 s statement timeout, `set_allowlist` propagated the error with `?` and the whole search failed. A per-page fallback already existed, but only mailboxes over the cap used it.

## Fix

A failed or timed-out set read now takes that fallback: the search covers the inboxes and checks each page of hits against the view, for Sent, Drafts and Calendar, whether the view is asked for or left out. The reads keep their 5 s timeout: cold reads of 2 to 5 s are common for mailboxes with 5,000 to 10,000 sent threads, and a shorter limit would send those searches to the sparser per-page check. The unified search span records each view's path (`allowlist`, `over_cap` or `read_failed`) and the allowlist's size.

## How it was found

Production traces showed the sent-thread read reaching its 5 s timeout, and the unified searches in the same traces ended in 500s. Plans and cold-read timings on the production replica gave the read's cost by mailbox size. Profiles on the production search cluster compared the allowlisted and per-page paths.

## Prevention

Core tests fail every set read in turn, asked for and left out, and assert the search falls back and records `read_failed`. Database tests hold a lock and assert each read is cancelled by its statement timeout, failing rather than hanging when a read has none. A span test checks the fields are declared and recorded once per view. The span fields show the fallback rate in production traces.

## Prior art

- [#1092](https://github.com/macro-inc/macro-internal/pull/1092): a Postgres read that only narrows the OpenSearch query falls back to the unnarrowed path when it fails (`SenderPath::ReadFailed`) and records the path on the span; this change applies the same rule to the view allowlist.
- [#11065](https://github.com/macro-inc/macro/pull/11065): introduced the Sent, Drafts and attachment filters in search and the thread-set allowlist; it defined the per-page fallback for over-cap mailboxes, but not one for a failed read.
