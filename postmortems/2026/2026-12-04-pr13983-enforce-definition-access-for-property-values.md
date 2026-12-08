---
pr: 13983
title: "fix(properties): enforce definition access for property values"
date: 2026-12-04
area: "properties"
crates:
  - "properties"
paths:
  - "crates/databases/properties/core/src/service_impl.rs"
  - "crates/databases/properties/core/src/service_impl/visibility.rs"
  - "crates/databases/properties/inbound/src/axum_router/test/crm_contact_access.rs"
severity: user-facing
source: written
---

# fix(properties): enforce definition access for property values

[#13983](https://github.com/macro-inc/macro/pull/13983).

## Symptom

A shared record exposed another user's personal property name and stored value.
Select values appeared as option IDs because the viewer could not read their
definition. A viewer with record edit access could also remove the assignment.

## Root cause

Entity receipts authorized the parent record, while property value reads filtered
ownership only for tags. Definition catalogs used stricter ownership checks.
Value mutation methods likewise checked record edit access without checking
whether the caller could read the property definition.

## Fix

Apply definition ownership in the shared properties domain for single, bounded,
and bulk reads and every generic value mutation. Batch team membership checks
across bulk reads, intersecting scopes when several viewers name the same target.
Return not found for inaccessible definitions and omit their
names and values from lists, preserving owner and team access.

## How it was found

Reproduced through the app on disposable shared records, confirmed a removal
with a read-only database query, and traced the value and definition boundaries.
Activity history has a separate read path and is handled in a follow-up fix.

## Prevention

A database-backed regression covers personal text and select values on CRM
contacts, documents, and tasks. It checks owner reads and edits, teammate
omission and rejected writes, shared team properties, and the HTTP adapter.
The regression fails against the previous implementation.

## Prior art

- [#12067](https://github.com/macro-inc/macro/pull/12067) resolved select labels
  through viewer-visible definitions but left personal fields on shared records
  as an acknowledged limitation.
- [#4615](https://github.com/macro-inc/macro/pull/4615) centralized property
  authorization with entity receipts across HTTP, GraphQL, and tools.
- [#6270](https://github.com/macro-inc/macro/pull/6270) preserved team-scoped
  property definitions and options in the bulk loader.
