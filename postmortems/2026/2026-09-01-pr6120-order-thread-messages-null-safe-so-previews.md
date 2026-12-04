---
pr: 6120
title: "fix(email): order thread messages null-safe so previews resolve the subject"
date: 2026-09-01
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-773d0b6612870f6750de395ca225fb4d180682d34c80b269bf53edba5a93e3a3.json"
  - "crates/email/fixtures/email_thread.sql"
  - "crates/email/src/outbound/email_pg_repo/test/thread.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
severity: user-facing
source: backfilled
---

# fix(email): order thread messages null-safe so previews resolve the subject

[#6120](https://github.com/macro-inc/macro/pull/6120), merged 2026-09-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Email mention previews re-resolve the subject via `getThread(limit:1)` and read `messages[0].subject`, but `messages_by_thread_id_paginated` ordered by a bare `internal_date_ts DESC` (NULLS FIRST, no tiebreaker), so a NULL-date message floated to the page head and a single-row fetch landed on it — rendering "No Subject" while opening the thread showed the real one. Reorders by `COALESCE(internal_date_ts, sent_at, created_at) DESC, id DESC` (matching `latest_content_message_rows`) so the page head is deterministic and null-safe.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
