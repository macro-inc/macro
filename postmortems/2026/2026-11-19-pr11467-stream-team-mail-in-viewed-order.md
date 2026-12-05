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
source: enriched
---

# fix(email): stream team mail in viewed order

[#11467](https://github.com/macro-inc/macro/pull/11467), merged 2026-11-19.

## Symptom

Address-filtered Team All Mail requests sorted by ViewedUpdated reached the ten-second deadline on a large mailbox fixture.

## Root cause

The sort used the general candidate path, which sorted and checked matching mail before emitting a page.

## Fix

`team_scope.rs` extends the team reader to ViewedUpdated. It gets saved views by indexed equality for sparse reads and merges viewed and unviewed inbox streams in index order for dense reads.

## How it was found

The million-thread fixture timed out across all eight tested statistics, plan, and scope combinations.

## Prevention

`crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test/viewed.rs` and `crates/email/src/outbound/email_pg_repo/test/crm_team_read/viewed.rs` cover the viewed sort.

## Prior art

None found.
