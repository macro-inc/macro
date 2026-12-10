---
pr: 529
title: "fix(crm): show company and person edits on other devices without a reload"
date: 2026-12-10
area: "crm"
crates:
  - "crm_core"
  - "soup_realtime_outbound"
  - "entity_access_outbound"
  - "complete_graph"
  - "document_storage_service"
  - "web"
  - "docs"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/queries/company-contacts.ts"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/queries/remote-edits.test.ts"
  - "apps/web/src/features/crm/queries/remote-edits.ts"
  - "apps/web/src/lib/queries/soup/graphql/crm-record-revalidation.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/crm-record-revalidation.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "crates/databases/crm/core/src/company_logo.rs"
  - "crates/databases/crm/core/src/lib.rs"
  - "crates/databases/crm/core/src/record_changes.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/crm_entity_users.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/crm_entity_users/test.rs"
  - "crates/graphql/complete_graph/src/schema/test/crm_record/archived_company.rs"
  - "crates/graphql/complete_graph/src/schema/test/crm_record/archived_company/fakes.rs"
  - "crates/graphql/complete_graph/src/schema/test/crm_record/archived_company/realtime_viewers.rs"
  - "crates/search/soup/soup_realtime/AGENTS.md"
  - "crates/search/soup/soup_realtime/outbound/AGENTS.md"
  - "crates/search/soup/soup_realtime/outbound/Cargo.toml"
  - "crates/search/soup/soup_realtime/outbound/src/crm_records.rs"
  - "crates/search/soup/soup_realtime/outbound/src/crm_records/test.rs"
  - "crates/search/soup/soup_realtime/outbound/src/lib.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr529-show-company-and-person-edits-on-other-devices.md"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: written
---

# fix(crm): show company and person edits on other devices without a reload

[#529](https://github.com/macro-inc/macro-internal/pull/529).

## Symptom

A person's role or email address changed on a phone stayed old for over a
minute in a People list open in another browser, and only a reload showed it.
The same held for every built-in field of a person or company and for an open
record.

## Root cause

Built-in company and person writes only wrote SQL. Soup realtime maps only
custom property events to CRM records, so nothing told other viewers a row
changed. Within one browser every list updates through the GraphQL cache, which
hid the gap. The open record and the company's Team list are REST reads that
nothing re-read either. The CRM audience query behind Soup patches also ignored
private visibility, so it would have named the whole team for a private record.

## Fix

The CRM service calls a `RecordChanges` port after each committed built-in
write. `soup_realtime_outbound` implements it like the agent session list
signal: it patches the record for its current audience on a tracked task, and
each recipient's subscription reads the row as them, so viewer-dependent
fields never cross viewers. The audience query now applies the same private
visibility predicates as the per-user access checks. On the web, a registry fed
by the Soup websocket re-reads an open record, address lookup or Team list when
the patch differs from it, so the editing device's own echo reads nothing.

## How it was found

A cross-device walk of the new Role field on dev.

## Prevention

`crm_core` checks that stored edits signal their record and refused ones
don't. `soup_realtime_outbound` checks the patch reaches the record's viewers.
`crm_entity_users` checks a private record reaches only its owner, and fails on
the old query. `complete_graph` subscribes two viewers to one patch and checks
each gets their own view, with no archived row for the member. Web tests cover
the re-read rules and the one-run-per-owner registry.

## Prior art

- #7151: pull-request list fields reached other viewers only after a direct publish path was added; the same gap for a different entity.
- #6139: missing Soup patches fixed by naming an explicit access source; recipients must come from current access.
- #7962: Soup patches hydrate from the primary, so a recipient reads the row just written.
- #13038: access removals need former-audience patches; archive and restore follow in their own change.
- #12807, #13993: TanStack reads outside the normalized cache need explicit realtime wiring, owned by one helper.
