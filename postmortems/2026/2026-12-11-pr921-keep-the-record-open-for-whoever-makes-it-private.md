---
pr: 921
title: "fix(crm): keep the record open for whoever makes it private"
date: 2026-12-11
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "backend_integration_tests"
  - "macro_db_client"
paths:
  - "crates/databases/crm/core/src/companies_repo.rs"
  - "crates/databases/crm/outbound/src/companies_repo/contact_update.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/contact_update.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/visibility_change.rs"
  - "crates/databases/crm/outbound/src/companies_repo/visibility_change.rs"
  - "crates/databases/crm/outbound/src/member_access.rs"
  - "crates/databases/crm/outbound/src/record_visibility.rs"
  - "crates/macro_db/macro_db_client/migrations/20261211124448_crm_own_visibility_advances.sql"
  - "crates/testing/backend_integration_tests/tests/crm/http/record_visibility.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): keep the record open for whoever makes it private

[#921](https://github.com/macro-inc/macro-internal/pull/921).

## Symptom

Choosing Just me on a CRM company or person, or moving a person into your own private company, reloaded the whole record to its loading skeleton and dropped keyboard focus to the page, and every other open view emptied with it. Choosing Team right after could do the same.

## Root cause

A member's cache retires everything when their CRM visibility revision rises, because a rise means a record they could see was hidden from them. The revision was one counter per team, advanced by every change that hides a record, with no record of who made it, so the person who made the change got the same signal as their teammates. Their cache cleared and every view remounted, although they keep the record: they own it on Just me, and a person moves under a private company only when the mover owns that company. The access hint is memoized for a few seconds, so the higher value could arrive on the next request, which is why a following Team choice looked affected too.

## Fix

Each member's revision is now the team's less the advances they made themselves (`team_user.crm_own_visibility_advances`, counted in the same transaction as the advance). Teammates still see it rise and retire their caches; the person who made the change sees nothing move. The value per member never decreases, since an own change raises both counters and a teammate's raises only the team's, and at deploy it equals today's team value, so installed clients see no lower revision. If the member's row is held, as it is while they are removed from the team, the count is skipped rather than waited on, so the change cannot deadlock with the removal and that member's cache retires once as before. Clients, the cache engine and the native builds are unchanged.

## How it was found

A keyboard dev walk of the private CRM records rollout.

## Prevention

The repository tests make a company and a person private and move a person under a private company, and check that the actor's revision stays while a teammate's rises; another test advances the revision as two members in turn. The HTTP test reads `/member-access` as the owner and a teammate after Just me. All fail without the change.

## Prior art

- #837: a repeated proof retired the cache on every recheck after #636 added the visibility revision; that fix stopped clearing when nothing changed, while here the revision really did change, for the wrong person.
- #14001: an authority change that wasn't an access loss retired every query and remounted routes; retirement should follow real access loss, as here.
- #9461: authorization results tied to the denial version current at the request; the revision here is that version, now per member.
