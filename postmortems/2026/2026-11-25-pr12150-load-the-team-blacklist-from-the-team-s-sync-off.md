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
source: backfilled
---

# fix(crm): load the team blacklist from the team's sync-off companies

[#12150](https://github.com/macro-inc/macro/pull/12150), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

CRM settings and the email sharing dialog load the team blacklist on every open, and every privacy change returns the same read. For a team with many companies the read could run into its 15 s statement timeout. It is the team's blocked domains plus the domains of its companies with email sync off, and it joined domains by team as well as companies by team:

- With stale statistics, the planner walked the team's whole domain list and, for each domain, re-checked every sync-off company of the team through a join filter, which grows as domains × sync-off companies.
- With fresh statistics, it read every team's sync-off companies through the all-teams `crm_companies_email_sync_off_idx` and filtered other teams away, so its cost grew with the table rather than the team.

## Fix

The read now selects the team's sync-off company ids first, in a `MATERIALIZED` CTE served by the existing `crm_companies_disabled_email_team_idx (team_id, id) WHERE NOT email_sync`, and joins their domains by company id. The fence keeps that index in charge whatever the statistics say. A domain's `team_id` is copied from its company when the domain is written (the only insert path, and company merges move domains only within a team), and companies don't change teams, so dropping the domain-side team predicate returns the same rows. The database itself doesn't enforce that equality; on the seed, no domain's team differs from its company's.

No new index: the sync-off index per team already exists. The archived-companies index added last (`crm_companies_hidden_team_idx`) can't serve this read, because the list also includes companies whose sync is paused without being archived.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
