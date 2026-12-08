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
source: enriched
---

# fix(email): order thread messages null-safe so previews resolve the subject

[#6120](https://github.com/macro-inc/macro/pull/6120), merged 2026-09-01.

## Symptom

An email mention could show No Subject even when opening the thread showed its subject.

## Root cause

`messages_by_thread_id_paginated` sorted by nullable `internal_date_ts DESC` without a tiebreaker. A dateless row sorted first and could supply the single-message preview.

## Fix

In `email_pg_repo/thread.rs`, sort by the first available internal, sent, or created timestamp, then by ID, both descending. The preview reads the deterministic first row.

## How it was found

_not recorded_

## Prevention

Added a dateless and subjectless fixture in `email/fixtures/email_thread.sql` and a limit-one regression in `email_pg_repo/test/thread.rs`.

## Prior art

None found.
