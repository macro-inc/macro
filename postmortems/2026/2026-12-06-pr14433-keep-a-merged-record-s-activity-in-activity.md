---
pr: 14433
title: "fix(crm): keep a merged record's activity in Activity"
date: 2026-12-06
area: "crm"
crates:
  - "entity_access_core"
  - "activity_outbound"
  - "agent_session_core"
paths:
  - "crates/entities/access/entity_access/core/src/ports.rs"
  - "crates/entities/access/entity_access/core/src/models.rs"
  - "crates/search/feeds/activity/outbound/src/entity_access_audience.rs"
  - "crates/ai/sessions/agent_session/core/src/activity.rs"
severity: user-facing
source: written
---

# fix(crm): keep a merged record's activity in Activity

[#14433](https://github.com/macro-inc/macro/pull/14433).

## Symptom

After two CRM people (or companies) were merged, every change made on the one merged away disappeared from the You and Team activity feeds and from an AI session's activity card. Only the "merged … into …" entry was left.

## Root cause

A merge leaves activity rows where they are, under the merged-away record's old id; the record's alias row (`crm_*_aliases`) says which record it went into. The feeds recheck current CRM access on every row through `EntityAccessService::visible_crm_entities`, and access checks are deliberately for exactly the id they are given: an old id names no record, so the check said no. The Team feed's SQL already followed the aliases (#13795), but the primary-backed recheck after it dropped the rows again. The merge work (#12145 and the merge itself) taught links, mentions, routes and previews to resolve old ids, but not the readers of history, which are the one place that keeps holding them.

## Fix

`visible_crm_history` resolves a page's old ids to the records they name now (`merged_crm_entity_ids`, one alias lookup per kind), checks access on those records only, and answers with the rows' own keys. The activity adapter and the session card use it; the card's bot path resolves the page once and mints each receipt for the current record. An old id still grants nothing on its own.

## How it was found

Reproduced on dev: a property change on a person showed in You, then vanished once that person was merged into another, while both rows were still stored under the old id.

## Prevention

Tests that fail on main: the activity adapter shows a merged-away row only while the record it went into is visible, and checks access on that record, never on the old id; the session card keeps such rows for a viewer and for a team bot, with one lookup per page. Postgres tests cover a member, a member without CRM access, an archived record (admins only) and another team, and keep `access_is_never_granted_through_an_old_id` passing.

## Prior art

- [#12145](https://github.com/macro-inc/macro/pull/12145) postmortems/2026/2026-11-25-pr12145-open-a-merged-contact-s-old-link-at-the-contact.md: an old id has to be resolved at every boundary that still holds one; there it was routes and property actions, here the activity readers.
- [#13795](https://github.com/macro-inc/macro/pull/13795) postmortems/2026/2026-12-04-pr13795-list-teammates-crm-changes-the-viewer-can-open-in-team.md: the Team feed's SQL rule for CRM rows; its recheck through entity access has to apply the same rule, aliases included.
