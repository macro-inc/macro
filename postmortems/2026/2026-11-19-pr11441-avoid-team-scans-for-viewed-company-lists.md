---
pr: 11441
title: "fix(crm): avoid team scans for viewed company lists"
date: 2026-11-19
area: "crm"
crates:
  - "crm"
paths:
  - ".sqlx/query-e82139b0ac96d84e7f6fee814da0106b7445a57ca6f77f5e8f6ab8e4f8666879.json"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/outbound/companies_repo/list_companies_for_soup.sql"
severity: user-facing
source: enriched
---

# fix(crm): avoid team scans for viewed company lists

[#11441](https://github.com/macro-inc/macro/pull/11441), merged 2026-11-19.

## Symptom

CRM company list queries could time out on a large team when database statistics were stale.

## Root cause

The viewed-company branch in `list_companies_for_soup.sql` could scan the team's companies for each history row.

## Fix

The inner bounded lookup tests only the history item's ID, so it uses the existing text ID index. The outer query applies team and visibility filters to the resulting row.

## How it was found

A 100,000-company fixture reproduced the slowdown and hit a 15-second measurement limit for larger histories.

## Prevention

No new regression test added.

## Prior art

None found.
