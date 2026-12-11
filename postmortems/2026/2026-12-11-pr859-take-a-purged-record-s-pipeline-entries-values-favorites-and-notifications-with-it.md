---
pr: 859
title: "fix(crm): take a purged record's pipeline entries, values, favorites and notifications with it"
date: 2026-12-11
area: "crm"
crates:
  - "apps/docs"
  - "crm_core"
  - "crm_inbound"
  - "crm_outbound"
  - "deleted_item_poller"
  - "favorites_outbound"
  - "notification_outbound"
  - "properties_outbound"
  - "sdk"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-0f7d5c9534628888c4df64cfcc0d83267bcdc947f58b8dc678dfaa19966c6b7e.json"
  - ".sqlx/query-10cb77b55183c910ac6db3247300007df7afd477a455c96abfa67dc0c1ed1b8b.json"
  - ".sqlx/query-70cc21af4cfbc05dca89bf25fc784a12710a8c98f7037a6cce3728cf7d6acfe0.json"
  - ".sqlx/query-7e3d40c9c246bf22e50a3f5cecf53a3af204b4d8b69474026d0635c18f9933dd.json"
  - ".sqlx/query-9296771ab02ef86e8501c9eae19a0a3076347833a19e6cc28db7f2c9d8070994.json"
  - ".sqlx/query-d68127440e8aeb94cb17f7adb72440b3ff682529b4c94ebe6f7a3f4432eafed3.json"
  - ".sqlx/query-da3ba627ba83ef6e1fe9236056f6f4ac9241e507042c6592fe932fc117d1be67.json"
  - "Cargo.lock"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/deletionPreview.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/databases/crm/core/src/mailbox_removal/deletion.rs"
  - "crates/databases/crm/inbound/src/mailbox_removal.rs"
  - "crates/databases/crm/outbound/AGENTS.md"
  - "crates/databases/crm/outbound/Cargo.toml"
  - "crates/databases/crm/outbound/src/companies_repo/test.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/helpers.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/mailbox_removal.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/record_deletion.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/trash_purge.rs"
  - "crates/databases/crm/outbound/src/crm_trash.rs"
  - "crates/databases/crm/outbound/src/database_locks.rs"
  - "crates/databases/crm/outbound/src/lib.rs"
  - "crates/databases/crm/outbound/src/record_merge.rs"
  - "crates/databases/properties/outbound/AGENTS.md"
  - "crates/databases/properties/outbound/src/lib.rs"
  - "crates/databases/properties/outbound/src/record_removal.rs"
  - "crates/databases/properties/outbound/src/record_removal/test.rs"
  - "crates/entities/favorites/outbound/AGENTS.md"
  - "crates/entities/favorites/outbound/src/lib.rs"
  - "crates/entities/favorites/outbound/src/removal.rs"
  - "crates/entities/favorites/outbound/src/removal/test.rs"
  - "crates/notifications/notification/outbound/AGENTS.md"
  - "crates/notifications/notification/outbound/src/lib.rs"
  - "crates/notifications/notification/outbound/src/removal.rs"
  - "crates/notifications/notification/outbound/src/removal/test.rs"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm-mailbox-removal/mailbox-removal.ts"
  - "postmortems/2026/2026-12-11-pr859-take-a-purged-record-s-pipeline-entries-values-favorites-and-notifications-with-it.md"
  - "services/deleted_item_poller_service/Cargo.toml"
  - "services/deleted_item_poller_service/src/context.rs"
  - "services/deleted_item_poller_service/src/handler.rs"
  - "services/deleted_item_poller_service/src/main.rs"
severity: user-facing
source: written
---

# fix(crm): take a purged record's pipeline entries, values, favorites and notifications with it

[#859](https://github.com/macro-inc/macro-internal/pull/859).

## Symptom

Once the CRM Trash deleted a removed company or person for good, its pipeline entries stayed in their pipelines naming a record nobody could open, and its own property values, favorites and notifications stayed filed under an id that no longer existed.

## Root cause

The purge deleted only the removal and its copies of the records. Deleting a record moves it into the Trash and leaves everything other features filed under it in place for a restore ([#809](https://github.com/macro-inc/macro-internal/pull/809)), so nothing ever deleted those rows: their tables name the record by a text id with no foreign key to cascade from, and pipeline rows can only change through the databases write path.

## Fix

The deleted-item poller purges one expired removal per transaction. For each copy CRM holds no record of again, it deletes the record's own values, favorites and notifications through new calls in their owning crates, then the removal (its parked discussions go with the copies), then the pipeline rows whose primary cell names only purged records, through the databases write path with record merge's lock order. A removal that fails waits for the next run without holding up the rest.

## How it was found

The design for deleting records outright said entries go at purge; #809 shipped the Trash with the purge left as it was for mailbox removals.

## Prevention

`crates/databases/crm/outbound/src/companies_repo/test/trash_purge.rs` deletes companies and people that have pipeline entries in a company and a person pipeline, own values, favorites and notifications, purges them, and checks each is gone while other entries, records and other items' references stay; it fails without the fix. It also checks a fully restored deletion's purge leaves the records' entries and values alone, and that a removal that cannot be purged doesn't hold up the next. Each owning crate's delete has its own test beside it.

## Prior art

- [#12712](https://github.com/macro-inc/macro/pull/12712): a merge left notifications filed under the removed id; the owning crate's call runs inside the merge transaction, as the three deletes here do.
- [#10047](https://github.com/macro-inc/macro/pull/10047): a trashed folder's databases and forms kept pointing at it until purge; cross-domain rows are cleaned through the owning domain.
- [#10942](https://github.com/macro-inc/macro/pull/10942): a poller purge doing everything in one run exceeded its budgets; this one takes one removal per transaction, at most 20 per run, with statement and lock timeouts.
- [#809](https://github.com/macro-inc/macro-internal/pull/809): Trash deletions, which left purge-time cleanup for this change.
