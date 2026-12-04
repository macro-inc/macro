---
pr: 11284
title: "fix(email): fetch team page matches by primary key"
date: 2026-11-18
area: "email"
crates:
  - "email"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test/stream_plan.rs"
severity: user-facing
source: backfilled
---

# fix(email): fetch team page matches by primary key

[#11284](https://github.com/macro-inc/macro/pull/11284), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Under stale statistics, a CRM Team email page can scan nearly an entire million-thread mailbox even when the record matches only 1,001 threads. PostgreSQL uses the mailbox index and leaves the matching IDs in `Filter` instead of using them to narrow the index read.

## Fix

- Deduplicate record or selected-policy thread IDs, then fetch each through a fenced lateral primary-key lookup before applying mailbox, thread and cursor filters. Single address branches can repeat a thread per message; deduplication preserves the old membership predicate.
- Preserve candidate discovery, the inbox stream, privacy and exclusion checks, conversation deduplication, preview selection and ordering. The probe and inbox SQL are byte-identical to main.
- Add a database regression that checks ordered results and primary-key lookup bounds under fresh/stale statistics and custom/generic plans; update the email crate guide. The regression rejects the old mailbox-index access path for 203 supplied IDs. It compares results using both the builder's actual bound arguments and the named prepared statement, verifies custom/generic plan counters, and requires a single primary-key equality scan with no more loops than distinct input IDs.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
