---
pr: 10834
title: "fix(crm): bound thread access checks to participant contacts"
date: 2026-11-16
area: "crm"
crates:
  - "entity_access"
paths:
  - ".sqlx/query-5e60605c7689402ba4c71e2a4edead45e596bad8a1c4425e586ea267f8697b80.json"
  - ".sqlx/query-750ed8feae8479fff3cf0d81cc386ef9e52733db8c707f38d1cca92924c626fc.json"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/thread_access.rs"
severity: user-facing
source: enriched
---

# fix(crm): bound thread access checks to participant contacts

[#10834](https://github.com/macro-inc/macro/pull/10834), merged 2026-11-16.

## Symptom

An access check or explanation for one email thread could read every contact in the
shared team when database statistics were stale.

## Root cause

The planner could flatten the participant-to-contact joins and choose a team-first plan
for the CRM opt-out subqueries.

## Fix

`crates/entity_access/src/outbound/pg_access_repo/queries/thread_access.rs` fences both
queries with lateral lookups so they start at participant addresses. Matching contacts
and optional companies are then read by their keys under the existing eligibility
predicates.

## How it was found

A synthetic PostgreSQL benchmark with stale statistics reproduced a scan of 100,000 team
contacts for a thread with five matching participants.

## Prevention

No new regression test added.

## Prior art

None found.
