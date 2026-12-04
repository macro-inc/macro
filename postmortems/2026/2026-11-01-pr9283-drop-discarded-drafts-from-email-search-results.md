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
source: enriched
---

# fix(email-search): drop discarded drafts from email search results

[#9283](https://github.com/macro-inc/macro/pull/9283), merged 2026-11-01.

## Symptom

Discarded Outlook drafts appeared in email search, where opening the hit could show a missing-file page.

## Root cause

Thread summary queries still used provider-missing draft rows retained as tombstones, even though thread reads excluded them.

## Fix

In `email_db_client/src/user_history.rs`, `get_thread_summary_info` excludes tombstoned drafts from its latest, earliest, and draft-state reads. Search summary data now matches thread visibility.

## How it was found

_not recorded_

## Prevention

`email_db_client/src/user_history/test.rs` covers discarded drafts in thread summaries.

## Prior art

None found.
