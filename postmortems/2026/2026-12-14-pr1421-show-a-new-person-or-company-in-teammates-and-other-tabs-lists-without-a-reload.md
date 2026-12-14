---
pr: 1421
title: "fix(crm): show a new person or company in teammates' and other tabs' lists without a reload"
date: 2026-12-14
area: "crm"
crates:
  - "crm_core"
  - "soup_realtime_outbound"
  - "agent_tools"
  - "agent_harness_service"
  - "document_storage_service"
  - "backend_integration_tests"
  - "web"
  - "docs"
paths:
  - "Cargo.lock"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/lib/queries/soup/graphql/crm-list-revalidation.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/crm-list-revalidation.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "crates/ai/primitives/agent_tools/src/bin/memory/context.rs"
  - "crates/ai/primitives/agent_tools/src/build_context.rs"
  - "crates/ai/primitives/agent_tools/src/tool_context.rs"
  - "crates/databases/crm/core/src/record_changes.rs"
  - "crates/databases/crm/core/src/service/create_as.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/search/soup/soup_realtime/outbound/src/crm_records.rs"
  - "crates/search/soup/soup_realtime/outbound/src/crm_records/test.rs"
  - "crates/testing/backend_integration_tests/Cargo.toml"
  - "crates/testing/backend_integration_tests/tests/crm/record_creates.rs"
  - "crates/testing/backend_integration_tests/tests/crm/record_creates/team.sql"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-14-pr1421-show-a-new-person-or-company-in-teammates-and-other-tabs-lists-without-a-reload.md"
  - "services/agent_harness_service/src/cognition/api/context/test.rs"
  - "services/agent_harness_service/src/cognition/server.rs"
  - "services/agent_harness_service/src/lib.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: written
---

# fix(crm): show a new person or company in teammates' and other tabs' lists without a reload

[#1421](https://github.com/macro-inc/macro-internal/pull/1421).

## Symptom

A company or person someone added didn't appear in a teammate's open
Companies or People list, or in the creator's other tabs, until a reload. On
dev, seven person creates and one company create sent the watching teammate no
realtime frame at all, while renames of the same records arrived within
seconds. A teammate's searched list didn't take a pushed record either, and
neither did one sorted A to Z.

## Root cause

The CRM's realtime port, `RecordChanges`, was added for edits and then for
archive, restore and visibility changes. Its doc said every writer of a
record's fields calls it, but the creates in `create_as.rs` never did, so a
new record had no patch for anyone. The agent tool CRM service, which runs AI
tools and the CSV, HubSpot and Attio imports, was built without a sender at
all, so its writes reached no one either. On the client, a list the on-device
cache can't keep (a search or A to Z) updates only when something re-reads it,
and nothing re-read it for a pushed CRM record.

## Fix

Every create in `create_as.rs` calls `records_created` after its repository
call returns, which is after its transaction commits, so a refused or
rolled-back create sends nothing. The patch goes to the record's current
audience: the team's CRM members for a Team record, the owner alone for a Just
me one. The company a person's address makes is announced with them. The agent
tool CRM service takes the host's sender. `SoupCrmRecordChanges` queues creates
behind one publisher at a time, so an import's rows go out in batches of up to
200 records with one audience read each, the shape `publish_in_batches` gives
archives and deletions, while a lone create goes out at once. A publisher that
stops early, by a panic or a dropped task, hands over to the next create. On
the client, `revalidateCrmListsForSoupUpdates` re-reads an unmaintained list
for a pushed record it doesn't show and could: its archived filter matches,
and its search, mirrored from the server's (website addresses included), finds
the record, or with no search the record is new. An A to Z list therefore
doesn't re-read for every older record a teammate or email sync changes.
Patches arriving together make one pass, and a stream of them starts at most
one pass every 5 seconds.

## How it was found

A dev walk of the create dialogs as two teammates, followed by a diagnosis
with a websocket recorder on the teammate's tab: creates sent no frame, and
renames did.

## Prevention

`crm_record_creates` (backend integration tests) creates through the service
over real storage, access checks and the real Soup audience. A Team company
reaches every teammate with CRM access, and a Just me one only its owner. A
Team person reaches them with the company their address made. A Just me person
reaches only their owner, and a refused create reaches no one. The first three
fail on main, as does the service test that a committed create tells its viewers
and a refused one doesn't. The sender tests cover a lone create, creates
batched behind a publish in flight, 200-record batches, and a publisher that
panicked or was dropped mid-publish. The client tests cover a matching patch
re-reading a searched list (website-address searches included), a
non-matching or already shown record reading nothing, archived and active
lists reading only for their own records, an A to Z list reading for a new
record but not a change to an older one, and a stream of patches reading a
list once per interval.

## Prior art

- [#529](https://github.com/macro-inc/macro-internal/pull/529): the
  `RecordChanges` port for edits, sent after the write commits; this fix
  follows it for creates.
- [#553](https://github.com/macro-inc/macro-internal/pull/553): restore sends
  `Updated` to the current viewers, as a create now does.
- [#968](https://github.com/macro-inc/macro-internal/pull/968) and
  [#1166](https://github.com/macro-inc/macro-internal/pull/1166): batch with
  `records_changed`, 200 records per call and one audience read per batch,
  without blanket list re-reads.
- [#8701](https://github.com/macro-inc/macro/pull/8701) and
  [#552](https://github.com/macro-inc/macro-internal/pull/552): refresh mounted
  unmaintained lists that could include the new entity, through
  `refreshActiveGraphqlSoupQueries`.
- [#8458](https://github.com/macro-inc/macro/pull/8458): an import path needs
  its own publish, or its records stay invisible until a reload.
- [#6139](https://github.com/macro-inc/macro/pull/6139) and
  [#7151](https://github.com/macro-inc/macro/pull/7151): a write outside Soup
  realtime never reaches other viewers; recipients come from the entity's own
  access.
- [#6874](https://github.com/macro-inc/macro/pull/6874): realtime fanout
  never blocks the write path; patches go out on tracked tasks.
