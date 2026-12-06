---
pr: 13960
title: "fix(routines): event routines require relationship access, never anyone-with-the-link access"
date: 2026-12-04
area: "routines"
crates:
  - "docs"
  - "entity_access"
  - "scheduled_action"
paths:
  - ".sqlx/query-27c0e22e3cf6cc6997a7fb13a2584af18f670e82b5d872a4593a519aa8edb76f.json"
  - ".sqlx/query-8499d162cf9231af0c6f31cff9ed222c9cf945b0c48ae4d74fe6cb78eb08209b.json"
  - ".sqlx/query-8611553ad006066cda380b1e22f586bdac484ea189aae8dca521d3070c13e76e.json"
  - ".sqlx/query-9646eff91dc45b60761e4a188aa12e8d2845bf7c4d0ee906ef64a16e12bd2852.json"
  - ".sqlx/query-c59d0719951956943a7a3d8ad75bff0d06aa76772abc3c87f360b99766dafac2.json"
  - "apps/docs/product/routines.mdx"
  - "crates/entity_access/AGENTS.md"
  - "crates/entity_access/src/domain/ports.rs"
  - "crates/entity_access/src/domain/service.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/call_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/call_access/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/channel_role.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/channel_role/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/document_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/document_access/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/thread_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/thread_access/test.rs"
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/src/outbound/event_access.rs"
  - "crates/scheduled_action/src/outbound/event_access/test.rs"
  - "crates/scheduled_action/src/outbound/event_content/routine_event/test.rs"
  - "crates/scheduled_action/src/outbound/event_content/test.rs"
  - "crates/scheduled_action/tests/event_routines.rs"
  - "postmortems/2026/2026-12-04-pr13960-event-routines-require-relationship-access.md"
severity: user-facing
source: written
---

# fix(routines): event routines require relationship access, never anyone-with-the-link access

[#13960](https://github.com/macro-inc/macro/pull/13960), opened 2026-12-04.

## Symptom

An event routine could be admitted and run for a document, task, channel,
email thread or call its owner reached only through an anyone-with-the-link
share or a public channel's open membership, with no relationship to it.

## Root cause

`EventAccessAdapter` (`crates/scheduled_action/src/outbound/event_access.rs`)
authorized each event with `generate_entity_access_receipt`, the check that
opens an entity for a viewer. That check grants a public link's level to
anyone, and a public channel to anyone, participant or not. Event audiences
span every owner's routines, so the audience rule decides only who is
considered and the access check is the only gate: the viewer check was the
wrong one for it.

## Fix

`entity_access` gains `generate_relationship_access_receipt`: documents
(tasks included), email threads and calls count only ownership, shares,
team, project and channel grants and team links; channels count only
participation, or view-only for a team channel's team. The document, thread
and call queries take one bound flag that leaves public links out, so both
checks share their SQL. The adapter, used by admission and by dispatch for
every routine and sub-routine, authorizes through it.

## How it was found

Not recorded here.

## Prevention

The entity_access query tests check every link and channel kind against the
relationship check. `tests/event_routines.rs` drives admission and dispatch
through the harness's adapter on Postgres: events on linked entities and an
unjoined public channel admit nothing, a share or team grant or channel
participation admits and runs, and access removed before dispatch cancels
the run as `AccessDenied`. Both fail against the old adapter. The
`entity_access` and `scheduled_action` AGENTS.md files say which check event
routines use and why.

## Prior art

- [#11360](https://github.com/macro-inc/macro/pull/11360) widened the event audience to inbox delegates and kept the access check as the gate; the gate was this check.
- [#10325](https://github.com/macro-inc/macro/pull/10325) made reading a routine owner-scoped; a different routine path, same rule that relationship, not reach, decides.
