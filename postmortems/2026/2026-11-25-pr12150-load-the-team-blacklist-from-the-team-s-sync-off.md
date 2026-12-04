---
pr: 12150
title: "fix(crm): load the team blacklist from the team's sync-off companies"
date: 2026-11-25
area: "crm"
crates:
  - "crm"
paths:
  - ".sqlx/query-17eb106542562e54d7a85d3ff6984e11b3dae348aa5d1ec71bc2ccf38e9aff62.json"
  - ".sqlx/query-be687cda8ba348e95934fa0210b105200a902948fb9064ad75990fec20f6131a.json"
  - "crates/crm/src/outbound/companies_repo/email_privacy.rs"
severity: user-facing
source: enriched
---

# fix(crm): load the team blacklist from the team's sync-off companies

[#12150](https://github.com/macro-inc/macro/pull/12150), merged 2026-11-25.

## Symptom

The team blacklist lookup could hit the 15-second database timeout when opening CRM settings or the email sharing dialog.

## Root cause

The planner could compare every team domain with each sync-off company or scan sync-off companies across all teams.

## Fix

Materialize the selected team's sync-off company IDs in `email_privacy.rs` and join to their domains. Union the result with the team's explicitly blocked domains.

## How it was found

The PR body records query plans under fresh and stale statistics.

## Prevention

No new regression test added.

## Prior art

None found.
