---
pr: 553
title: "fix(crm): update teammates' open lists when a record is archived or restored"
date: 2026-12-10
area: "crm"
crates:
  - "crm_core"
  - "soup_realtime_outbound"
  - "document_storage_service"
  - "web"
  - "docs"
paths:
  - "Cargo.lock"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/company-contacts.ts"
  - "apps/web/src/features/crm/queries/company-visibility.test.ts"
  - "apps/web/src/features/crm/queries/remote-edits.test.ts"
  - "apps/web/src/features/crm/queries/remote-edits.ts"
  - "apps/web/src/lib/queries/soup/graphql/crm-record-revalidation.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/crm-record-revalidation.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "crates/databases/crm/core/src/record_changes.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/search/soup/soup_realtime/AGENTS.md"
  - "crates/search/soup/soup_realtime/outbound/AGENTS.md"
  - "crates/search/soup/soup_realtime/outbound/Cargo.toml"
  - "crates/search/soup/soup_realtime/outbound/src/crm_records.rs"
  - "crates/search/soup/soup_realtime/outbound/src/crm_records/test.rs"
  - "docs/agent-guide/crm.md"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: written
---

# fix(crm): update teammates' open lists when a record is archived or restored

[#553](https://github.com/macro-inc/macro-internal/pull/553).

## Symptom

After an admin archived a company or person, teammates' open People and
Companies lists kept the row and an open record stayed editable until they
reloaded. A restored record stayed missing the same way.

## Root cause

Archive and restore wrote SQL only; the edit signal added for built-in fields
did not cover them. Telling viewers afterwards is not enough on its own: an
archived record leaves the audience query for plain members, so a lookup after
the write no longer finds the people who need to drop it.

## Fix

The CRM service reads each record's viewers before an archive, writes, then
calls `RecordChanges::visibility_changed`. `soup_realtime_outbound` sends
`Deleted` to the viewers who lost the record and `Updated` to those who still
see it; a restore sends `Updated` to its current viewers. A company archive
covers its people, as the write does, up to 50 of them: each person costs a
message per viewer, so a larger company is sent as the company alone. On the
web, Soup deletions of people and companies re-read the open record, address
lookups and Team lists that hold them, and the existing ready gate shows the
record unavailable. A company's archive or restore also re-reads its open
people and Team list, and an archive re-reads open People lists, which covers
companies sent alone. The restoring device re-reads its own open Team list when
it was read while the company was archived and so holds no one.

## How it was found

The cross-device walk of the built-in field edits, which left archive and
restore to their own change.

## Prevention

`crm_core` tests check that an archive reads viewers before it writes and
tells them after, that a refused or failed write tells no one, and that a
company of 51 people is told as itself alone.
`soup_realtime_outbound` tests check that a member who loses an archived record
gets `Deleted`, an admin gets `Updated`, an already archived person sends no
`Deleted`, and a restore reaches current viewers. Web tests check that a
removed record re-reads its open views, that a company archive or restore
re-reads its people and open People lists, that a restore refills the
restoring device's empty Team list, and fail on the old code.

## Prior art

- [#13038](https://github.com/macro-inc/macro/pull/13038): access removals reach no one when the audience is read after the write; read it before and send removals to former viewers. Archive follows it, including logging and carrying on when that read fails, as projects do.
- [#9178](https://github.com/macro-inc/macro/pull/9178): Soup realtime picks recipients from current access, so a change that removes access first reaches nobody by lookup.
- [#432](https://github.com/macro-inc/macro-internal/pull/432): a record that stops being visible needs an explicit `GraphqlCacheDeletion`; an `Updated` for it is dropped at hydration.
- [#12526](https://github.com/macro-inc/macro/pull/12526): a realtime deletion must also leave the query-keyed caches outside the normalized cache; here open records, address lookups and Team lists.
- [#9502](https://github.com/macro-inc/macro/pull/9502): hide and restore must refresh the company's Team list.
- [#529](https://github.com/macro-inc/macro-internal/pull/529): the built-in field edit signal this extends to archive and restore.
