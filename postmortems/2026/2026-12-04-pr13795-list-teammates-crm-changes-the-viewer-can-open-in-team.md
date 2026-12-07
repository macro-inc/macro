---
pr: 13795
title: "fix(activity): list teammates' CRM changes the viewer can open in Team"
date: 2026-12-04
area: "activity"
crates:
  - "activity"
paths:
  - "crates/search/feeds/activity/outbound/src/pg_activity_repo/team_feed.sql"
  - "crates/search/feeds/activity/outbound/src/pg_activity_repo/test/teammate_feed.rs"
  - "crates/search/feeds/activity/AGENTS.md"
  - "docs/agent-guide/activity.md"
severity: user-facing
source: written
---

# fix(activity): list teammates' CRM changes the viewer can open in Team

[#13795](https://github.com/macro-inc/macro/pull/13795).

## Symptom

Activity's Team tab never showed a teammate's change to a CRM person or company, though the viewer could open the record and the same change showed on the teammate's own You tab and on the record's Activity.

## Root cause

`team_feed.sql` decides per entity type which rows a viewer may see. `crm_company` sat in the `entity_access` branch, which needs a grant to the viewer, their team or a channel; CRM records are opened through team membership and CRM access, and no grant is ever written for them, so the branch never matched. `crm_contact` had no case and fell to `ELSE false`. The Team tab (#8626) listed the types it had rules for and left the rest hidden until someone added them; people started recording activity later (#11898). Nothing chose to keep CRM out.

## Fix

A `viewer_crm` CTE reads the viewer's team row once: a member with CRM access, or an admin or owner, who alone also sees archived records. CRM rows are visible when their record, resolved through its merge alias, is on that team and is not archived (or the viewer is an admin or owner); a person at an archived company counts as archived. This is the rule of `get_crm_company_access` and `get_crm_contact_access`. With no such team row, CRM rows are dropped without reading a record. Each record is read by primary key in a subquery fenced with `OFFSET 0`: unfenced, with stale statistics on the CRM tables, the planner reached the record through `crm_contacts_team_id_idx` and walked the whole team per row.

## How it was found

A dev walk of #13767 (CRM names in Activity) found no CRM rows on the Team tab for any teammate.

## Prevention

`teammate_feed_shows_teammates_crm_records_the_viewer_can_open` covers a member with CRM access, an admin, a member without CRM access and a user on another team, over live, archived, archived-company and merged-away records. On main the member sees only a company granted from another team.

## Prior art

- [#8626](https://github.com/macro-inc/macro/pull/8626): the Team tab and `team_feed.sql`'s per-type visibility.
- [#11898](https://github.com/macro-inc/macro/pull/11898): people record activity like companies.
- [#13767](https://github.com/macro-inc/macro/pull/13767) (`2026-12-04-pr13767-name-the-crm-person-or-company-a-change-was-on.md`): Activity names CRM records; its dev walk found this.
