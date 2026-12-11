---
pr: 968
title: "fix(crm): tell everyone who loses a record to a private company to drop it"
date: 2026-12-11
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "soup_realtime_core"
  - "soup_realtime_outbound"
  - "backend_integration_tests"
paths:
  - ".sqlx/query-257461fa84dabc14125115fedd869f6f54f99f2770718b44c55dbdec465bf4b2.json"
  - "crates/databases/crm/core/src/auth/test.rs"
  - "crates/databases/crm/core/src/mailbox_removal/test.rs"
  - "crates/databases/crm/core/src/record_changes.rs"
  - "crates/databases/crm/core/src/record_visibility.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/record_visibility.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/visibility_change.rs"
  - "crates/databases/crm/outbound/src/companies_repo/visibility_change.rs"
  - "crates/databases/crm/outbound/src/record_visibility/company_people.sql"
  - "crates/integrations/integration_catalog/src/store/test.rs"
  - "crates/macro_db/macro_db_client/migrations/20261211175234_catalog_composio_serves_only_slack.down.sql"
  - "crates/macro_db/macro_db_client/migrations/20261211175234_catalog_composio_serves_only_slack.up.sql"
  - "crates/macro_db/macro_db_migrator/src/test/catalog_slack_only_after.sql"
  - "crates/macro_db/macro_db_migrator/src/test/catalog_slack_only_reverted.sql"
  - "crates/macro_db/macro_db_migrator/src/test/integration_catalog.rs"
  - "crates/search/soup/soup_realtime/AGENTS.md"
  - "crates/search/soup/soup_realtime/core/src/models.rs"
  - "crates/search/soup/soup_realtime/outbound/src/crm_records.rs"
  - "crates/search/soup/soup_realtime/outbound/src/crm_records/test.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/record_visibility.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/runbooks/composio.md"
  - "docs/runbooks/connector-catalog.md"
severity: user-facing
source: written
---

# fix(crm): tell everyone who loses a record to a private company to drop it

[#968](https://github.com/macro-inc/macro-internal/pull/968).

## Symptom

A person moved under a teammate's private company, and the people of a company with more than 50 of them made private, stayed in other members' CRM lists. Only a client-side cache clear on every visibility change hid it, and that clear reloaded every open view.

## Root cause

The move told only the person's viewers after the write, who no longer include the teammates who lost them. A company's visibility change told its people one by one only up to the archive path's 50-person cap, reading each person's viewers separately.

## Fix

A move reads the person's viewers before the write and tells those who lost them. A company's visibility change uses the company's viewers before the change for all its Team people, lists every one by id a page at a time on the `(company_id, id)` index, and sends each a `Deleted` that delivery checks against the company's current access. People private on their own are left out, since those viewers never saw them.

## How it was found

Removing the client's cache clear on a visibility change (it reloaded teammates' open views) showed which removals it had been standing in for.

## Prevention

Service tests expect a move to read the person's viewers before the write and tell them after it, and a 450-person company's visibility change to tell every person with the company's viewers. Delivery tests expect former viewers to get a `Deleted` for the company and each person, and none when the company is shared again before delivery. A repository test checks the people page skips private people and pages by id. Each fails on the old code.

## Prior art

- [#553](https://github.com/macro-inc/macro-internal/pull/553): archive reads viewers before the write and tells those who lost a record; this extends that to the two writes that didn't.
- [#529](https://github.com/macro-inc/macro-internal/pull/529): every CRM write that changes who sees a record needs its own signal.
- [#13038](https://github.com/macro-inc/macro/pull/13038): documents tell former accessors with a `Deleted` after a recheck, the mechanism used here.
- [#636](https://github.com/macro-inc/macro-internal/pull/636): added the client clear on a visibility revision advance that covered these gaps.
