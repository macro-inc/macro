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
source: enriched
---

# fix(email): fetch team page matches by primary key

[#11284](https://github.com/macro-inc/macro/pull/11284), merged 2026-11-18.

## Symptom

A CRM team email page could scan nearly all of a large mailbox despite a small set of matching threads.

## Root cause

PostgreSQL could use the mailbox index and leave the matching IDs as a filter when statistics were stale.

## Fix

Deduplicate matching thread IDs in `team_scope.rs` and fetch each through a fenced lateral primary-key lookup. Apply the remaining visibility, cursor, and ordering conditions to those candidates.

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test/stream_plan.rs` checks results and primary-key read bounds with fresh and stale statistics.

## Prior art

None found.
