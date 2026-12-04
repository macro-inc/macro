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
source: backfilled
---

# fix(crm): bound thread access checks to participant contacts

[#10834](https://github.com/macro-inc/macro/pull/10834), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

The CRM opt-out check for one email thread can scan all contacts in the shared team when statistics lag an import. Both the access check and its explanation query need predictable participant-first lookups.

## Fix

Use the existing call-link pattern: `CROSS JOIN LATERAL (... OFFSET 0)` fences the address lookup and the contact primary-key lookup; a left lateral fence keeps the optional company lookup keyed by id. The planner cannot flatten these back into a team-first join.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
