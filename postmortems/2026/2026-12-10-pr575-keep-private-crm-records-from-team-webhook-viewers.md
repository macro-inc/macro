---
pr: 575
title: "fix(crm): keep private CRM records from team webhook viewers who can't see them"
date: 2026-12-10
area: "crm"
crates:
  - "entity_access_outbound"
paths:
  - ".sqlx/query-1e12021c458752f58aa9ea5f6da308b441d7aff86a45c5754fdc65b29b4f0dcc.json"
  - ".sqlx/query-4d88303e0bec10291eb0ad5e809415cd1e92ace0446482077a6df715017efa5c.json"
  - ".sqlx/query-5f5382fef4715c53f2ccfc28b339d2e483a60f53c73f46824a08bf8767d39efb.json"
  - ".sqlx/query-c4bc1d3588a8c1f01d6ecb39f98a92886d1651138222ee9523d20a825558c130.json"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/entity_teams.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/entity_teams/test.rs"
  - "postmortems/2026/2026-12-10-pr575-keep-private-crm-records-from-team-webhook-viewers.md"
severity: internal
source: written
---

# fix(crm): keep private CRM records from team webhook viewers who can't see them

[#575](https://github.com/macro-inc/macro-internal/pull/575).

## Symptom

None seen: private CRM records can't be authored yet. Once they can, a
member's private company or contact, or a contact of a private company, would
count every teammate with CRM access as a viewer of team-workspace webhooks.

## Root cause

`crm_team` and `crm_team_viewers` in `entity_teams.rs` check CRM access and
archive state but not `visibility`. Private visibility was added query by
query, and these two were missed when `crm_entity_users` gained it.

## Fix

Both queries now apply the clauses `crm_entity_users` applies: a private
record, or a contact of a private company, reaches only its owner, and a
team owns such a record for webhooks only while its owner may see it.

## How it was found

Code reading while sending CRM archive and restore to their viewers, which
goes through `crm_entity_users`.

## Prevention

`private_crm_records_reach_only_their_owner` checks a private company, a
contact of a private company and a private contact through both queries,
including an owner who loses CRM access, and fails on the old queries.

## Prior art

- [#529](https://github.com/macro-inc/macro-internal/pull/529): the CRM Soup audience ignored private visibility; it fixed `crm_entity_users` only, leaving these two sibling queries.
- [#282](https://github.com/macro-inc/macro-internal/pull/282): private ownership spread across CRM surfaces query by query, the pattern that missed these.
- [#14644](https://github.com/macro-inc/macro/pull/14644): introduced CRM record visibility and private ownership.
