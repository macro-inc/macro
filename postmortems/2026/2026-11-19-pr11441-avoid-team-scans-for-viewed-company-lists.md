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
source: backfilled
---

# fix(crm): avoid team scans for viewed company lists

[#11441](https://github.com/macro-inc/macro/pull/11441), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Company lists can time out under stale statistics because every viewed-history row scans the team's companies. A private fixture with a 100,000-company team reproduces this with ordinary view histories: 1,000 views take about 390 ms for the visible list and 6.7 seconds for the hidden list; 10,000 and 50,000 views hit a 15-second measurement limit. [MACRO-6067](https://macro.com/app/task/01a1f175-73a4-7fab-aa70-c1c064b547f0).

## Fix

Keep only the history item's ID inside the existing per-company `LIMIT 1`, then apply team and visibility filters outside it. The existing `crm_companies_id_text_idx` serves one lookup per history row. Text comparison preserves malformed-history and foreign-team semantics. Explicit-ID branches, unviewed branches, hydration, sorting and keyset cursors stay byte-identical to main.

Update the CRM query guidance and regenerate the SQLx cache with unchanged result metadata. No index or migration is needed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
