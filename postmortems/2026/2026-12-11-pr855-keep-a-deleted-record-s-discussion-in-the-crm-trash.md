---
pr: 855
title: "fix(crm): keep a deleted record's discussion in the CRM Trash"
date: 2026-12-11
area: "crm"
crates:
  - "agent_session_outbound"
  - "apps/docs"
  - "crm_core"
  - "crm_inbound"
  - "crm_outbound"
  - "macro_db_client"
  - "messages_core"
  - "messages_outbound"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-19061e63e92a8fd9388ef38bd068ee8d752c518da9fe6c3ac499621decc68da9.json"
  - ".sqlx/query-326dc47e4960305ce1614a5f85e95d25a42414e04e5a3f22ad7d172a2fc3f7c4.json"
  - ".sqlx/query-3922487f2a71f256dc6b04abbbe2a1b7d4eba22c89b547a0316e5ec531a721a9.json"
  - ".sqlx/query-5cdd5b9773308a984140f9cc562e3ad1ff0268d8113ac2a9ebfda442312a9e27.json"
  - ".sqlx/query-6e97d802e45f128bee839bb77328d23e37063ca2e1037e2a59f55a8fedc04ee5.json"
  - ".sqlx/query-7381e8ce95b23f0e180bcacb52bc0ca2f0c1e87285d4cda6623f54198c46fbbd.json"
  - ".sqlx/query-c0ff92256236ab431b57294ae959bc7835598bd27a9e9f7bcbf474a00b4974a7.json"
  - ".sqlx/query-c543c0bcca36e166bc9995931b03511d1a3ba286917340fe8f5cc7068d577a17.json"
  - ".sqlx/query-d4b12bb35845a12a88489097499bd4dba5ac869bdecc2d84292d4178ae5ec124.json"
  - ".sqlx/query-dec39865f23f38a35df7c7c57c4e7e13c1cd9b0b7498a9c9d1ff6e447b777a26.json"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/queries/mailbox-removal.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-mailbox-removal.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/deletionPreview.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/removalErrorResponse.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/ai/sessions/agent_session/outbound/src/postgres.rs"
  - "crates/ai/sessions/agent_session/outbound/src/postgres/pull_request.rs"
  - "crates/ai/sessions/agent_session/outbound/src/postgres/test.rs"
  - "crates/comms/messages/core/src/ports.rs"
  - "crates/comms/messages/outbound/AGENTS.md"
  - "crates/comms/messages/outbound/src/lib.rs"
  - "crates/comms/messages/outbound/src/pg_message_repo.rs"
  - "crates/comms/messages/outbound/src/record_removal.rs"
  - "crates/comms/messages/outbound/src/record_removal/test.rs"
  - "crates/databases/crm/core/src/mailbox_removal.rs"
  - "crates/databases/crm/core/src/mailbox_removal/deletion.rs"
  - "crates/databases/crm/inbound/src/mailbox_removal.rs"
  - "crates/databases/crm/outbound/src/companies_repo/mailbox_removal.rs"
  - "crates/databases/crm/outbound/src/companies_repo/mailbox_removal/deletion.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/record_deletion.rs"
  - "crates/macro_db/macro_db_client/migrations/20261210232345_crm_parked_discussions.sql"
  - "crates/macro_db/macro_db_client/migrations/20261210232346_crm_validate_parked_discussions.sql"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm-mailbox-removal/mailbox-removal.ts"
  - "postmortems/2026/2026-12-11-pr855-keep-a-deleted-record-s-discussion-in-the-crm-trash.md"
severity: user-facing
source: written
---

# fix(crm): keep a deleted record's discussion in the CRM Trash

[#855](https://github.com/macro-inc/macro-internal/pull/855).

## Symptom

Deleting a CRM company or person refused any record with a discussion, so a team could not delete the records it had worked on most, even though the Trash promises 30 days to change its mind.

## Root cause

A discussion's messages name their CRM record through generated parent columns whose foreign keys cascade on delete ([#7011](https://github.com/macro-inc/macro/pull/7011)). Any hard delete of the record therefore deletes the discussion with it, and nothing kept a copy, so a deletion that had to stay restorable could only refuse such records.

## Fix

A deletion parks its records' discussions under `crm_company_removed` / `crm_contact_removed`, which no generated parent column maps, in one statement with their thread rows, inside the deletion's transaction and after the records are locked. Restore moves them back once the records exist again. A statement-level trigger on `crm_removed_records` deletes parked messages when their Trash copy goes, and the mention-cleanup trigger covers the parked types. Readers that decode the stored parent skip parked types; the refusal is gone.

## How it was found

Deleting records outright was asked for; the first change refused records with a discussion until this one.

## Prevention

`crates/databases/crm/outbound/src/companies_repo/test/record_deletion.rs` round-trips every message, thread and mention of a deleted company and person through delete and restore, checks that purge deletes the parked discussion with the mentions in it, and that a copy a restore leaves behind keeps its discussion parked. `crates/comms/messages/outbound/src/record_removal/test.rs` and the agent-session repository tests cover the park statement and the two readers that decode a parent. Each fails without its part of the fix.

## Prior art

- [#12121](https://github.com/macro-inc/macro/pull/12121): a merge moves a record's messages and thread rows in one statement because the thread's root key isn't deferrable; parking and restoring do the same.
- [#7143](https://github.com/macro-inc/macro/pull/7143): a parent type a reader didn't expect returned a 500, so every reader that decodes `parent_entity_type` was checked for the parked types.
- [#12712](https://github.com/macro-inc/macro/pull/12712): rows filed under a record move in the same transaction as the record; the discussion parks inside the deletion's.
- [#809](https://github.com/macro-inc/macro-internal/pull/809): Trash deletions, which refused records with a discussion until this change.
