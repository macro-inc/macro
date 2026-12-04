---
pr: 11467
title: "fix(email): stream team mail in viewed order"
date: 2026-11-19
area: "email"
crates:
  - "email"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test/selected.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test/viewed.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/viewed.rs"
  - "crates/email/src/outbound/email_pg_repo/test/crm_team_read.rs"
  - "crates/email/src/outbound/email_pg_repo/test/crm_team_read/viewed.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/design/crm-selective-email-contribution.md"
severity: user-facing
source: backfilled
---

# fix(email): stream team mail in viewed order

[#11467](https://github.com/macro-inc/macro/pull/11467), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Address-filtered Team All Mail pages sorted by ViewedUpdated fall back to General, which sorts and checks matching mail before returning a page. On the private million-thread mailbox fixture, all eight combinations of fresh/stale statistics, custom/generic plans and one/full-team scope hit the existing ten-second deadline.

## Fix

Extend the existing Team reader to this sort. Sparse matches fetch saved views by indexed thread/mailbox equality. Dense reads merge each inbox's viewed and never-viewed threads in their respective index orders, then apply the existing message, privacy and competing-copy checks. A saved view overrides message recency even when it is older.

Underfilled pages continue strictly below the last raw window in the same snapshot. Complete timestamp ties precede the ID tiebreaker; competing-copy priority never uses a page or refill cursor. Any later error discards accumulated rows. The existing request deadline covers all rounds.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
