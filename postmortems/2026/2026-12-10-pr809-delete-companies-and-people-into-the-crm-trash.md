---
pr: 809
title: "fix(crm): delete companies and people into the CRM Trash"
date: 2026-12-10
area: "crm"
crates:
  - "agent_attribution"
  - "apps/docs"
  - "crm_core"
  - "crm_inbound"
  - "crm_outbound"
  - "document_storage_service"
  - "graphql_crm"
  - "macro_db_client"
  - "sdk"
  - "sdk-mcp"
  - "web"
paths:
  - ".sqlx/query-005a93e19ac0d256b57046692b664b3f3a4d39217c0e9a5f269caf4569c3f1ee.json"
  - ".sqlx/query-0b2b97f3f3b04527f1fb28b958832a6b63a7784f2428e757790add57fa133a4b.json"
  - ".sqlx/query-10215fc38d4d4285ae0f238b6e6a3108421aaa3f40c490ca2598921462803da6.json"
  - ".sqlx/query-150b914f004e3a64846ad9c7bf8f247b8db2c77a92aa2f246bd32c4c8f63940d.json"
  - ".sqlx/query-16555081feb5ad9f24655f0d230c39d85c3e3512760379b9f9e99bcaaf0e80c7.json"
  - ".sqlx/query-22d5bdb1dfc2d6092dda71adcf544224d67c439781721e1fa50c87c3f156ffd8.json"
  - ".sqlx/query-29c932948be0ae946e9e272862d7c9d2ddd906dd9f8a3acc7609920344e7ec07.json"
  - ".sqlx/query-2bcd51c7829db4e73d2177490da1dcb554c25d3b8cfd9d10b88c5a2e250487d2.json"
  - ".sqlx/query-2bf8f944da5cce9baa05184df02df7cd93c5a5c1af5128e39c825a49f17b0b6d.json"
  - ".sqlx/query-2f8a2bf7a833004269327e9e3c58002061cccfcda79f11f2c1079b452433f65f.json"
  - ".sqlx/query-31d5b0d6199e3ba96a73afb6d99dc178adc36994ebe77fe74f16b33cfc687656.json"
  - ".sqlx/query-39e4d68c59c2fadf83a1d25c418ce12ad7185b3ba1f8080c31c8642853036b78.json"
  - ".sqlx/query-40f6f489049cd623f303289db9e3187cdf482eb6f15fd563b312a5422985104e.json"
  - ".sqlx/query-478aeb23356f31bd6e1531794fc8d0e13b290d4f386e7036eea9873b5b67a2ec.json"
  - ".sqlx/query-55ca2ca4bc8b5676478475fdd72564cd7ef159fab0819da2cc16077ca8297993.json"
  - ".sqlx/query-6000d3c3b156df2e2c2e947c7e38b3db9c31f7a37d97d33ca438e09300bdbb95.json"
  - ".sqlx/query-60e6f939aef58e6157d491296c76f910605793433f1ad38c40b77327a407f773.json"
  - ".sqlx/query-682f386a9a940c702bc10c141f4999328ef741c8814e17b2a8e1d7fb2c13bb0c.json"
  - ".sqlx/query-6db3b635859a4a58e4e6d0e258abdedcef0b808b6bfb545f28f3b86d841c1ff4.json"
  - ".sqlx/query-804f3c8691624cb0f05a6e10490495bb08076fda5a623213c1b131e6d9d4f088.json"
  - ".sqlx/query-9b8a7f01501080baf6f6e352e3d3f97a422a9bb17dfcee1894b647f0a77aa497.json"
  - ".sqlx/query-af3f4ad580b7537a2d4448de37fc13c18cc04d1ec449b62bb686c8acd2d0623a.json"
  - ".sqlx/query-afdd81aa3332040941f822f99eed2228ff3fd5346fed967a656c68b10fbbd878.json"
  - ".sqlx/query-b005c030e1ca3b4198550b9516d4bac88f7f82916e5584403e4b2297116ba629.json"
  - ".sqlx/query-b9e42fc68a93a736f565fbb60e42c49ca3a44a8b1181f470d7c059e868ee4bb0.json"
  - ".sqlx/query-bd7f254b5bd2e3fa75329e976da909a792178293674d4fca1b6e9dbdc696394a.json"
  - ".sqlx/query-c5bb2cdd91a6354314e92b8db86acb901a454e25c55199e13f483b47f72e8b13.json"
  - ".sqlx/query-c7e9b800e78d05f05421134c198bedc252b4e60ed32da2176ed5118e7166a510.json"
  - ".sqlx/query-caf75d8af68574aa60cc4f92575233d9d75902007b423e8392e98689ef8d8927.json"
  - ".sqlx/query-d20221350965f476d2c457c4d112e41b97c16e40cefcfcab3a78a61a0b74d670.json"
  - ".sqlx/query-d27b40cae98bb805dc5fd0f5d8582ab1c6979bf4634ddd8980f4902a3e50aa04.json"
  - ".sqlx/query-d8a5d6cacb8c6ffc2b43ee3cc33528463beb2de1c8d649f0b680185c268ef01b.json"
  - ".sqlx/query-dbcb04b689d15a888dea0534a84384932b3e4ba743680adf69847324f2ae2a94.json"
  - ".sqlx/query-e0742614444144867b1ed35f7a482126ff48de79c0d26edfc6ceb400e86aac0c.json"
  - ".sqlx/query-f291900396a5cf05e2f4d8e4a4c229f2dc9d42048c984ecb874a7a613495de53.json"
  - ".sqlx/query-fc88947d2491601c0cb5683a70fcfc807b33f1432c31fa977e91dfcb230e706f.json"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/core/mailbox-removal.ts"
  - "apps/web/src/features/crm/mailbox-removal-settings.tsx"
  - "apps/web/src/features/crm/queries/mailbox-removal.ts"
  - "apps/web/src/features/crm/views/shared/mailbox-removal.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-mailbox-removal.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/deletionCommand.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/deletionOutcome.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/deletionPreview.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/deletionPreviewRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/recordRemoval.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/recordRemovalLinkId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/recordRemovalMailbox.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/recordRemovalMailboxUserId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/removalErrorResponse.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/removalKind.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/restoreConflict.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/restoreConflictReason.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/restoreOutcome.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/databases/crm/core/src/mailbox_removal.rs"
  - "crates/databases/crm/core/src/mailbox_removal/deletion.rs"
  - "crates/databases/crm/core/src/mailbox_removal/service.rs"
  - "crates/databases/crm/core/src/mailbox_removal/test.rs"
  - "crates/databases/crm/inbound/src/mailbox_removal.rs"
  - "crates/databases/crm/outbound/src/companies_repo.rs"
  - "crates/databases/crm/outbound/src/companies_repo/company_domains.rs"
  - "crates/databases/crm/outbound/src/companies_repo/email_privacy.rs"
  - "crates/databases/crm/outbound/src/companies_repo/mailbox_removal.rs"
  - "crates/databases/crm/outbound/src/companies_repo/mailbox_removal/deletion.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/fixtures/mailbox_removal.sql"
  - "crates/databases/crm/outbound/src/companies_repo/test/mailbox_removal.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/record_deletion.rs"
  - "crates/graphql/graphql_crm/src/mutations.rs"
  - "crates/graphql/graphql_crm/src/mutations/mailbox_removal.rs"
  - "crates/macro_db/macro_db_client/migrations/20261210205917_crm_record_deletions.sql"
  - "crates/macro_db/macro_db_client/migrations/20261210205918_crm_blocked_domains_removal_index.sql"
  - "crates/macro_db/macro_db_client/migrations/20261210205920_crm_blocked_domains_removal_fk.sql"
  - "crates/macro_db/macro_db_client/migrations/20261210205921_crm_validate_record_deletions.sql"
  - "crates/types/models/agent_attribution/src/scope.rs"
  - "crates/types/models/agent_attribution/src/scope/test.rs"
  - "docs/agent-guide/crm.md"
  - "packages/sdk-mcp/src/__snapshots__/kinds.snapshot.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm-mailbox-removal/mailbox-removal.test.ts"
  - "packages/sdk/src/entities/crm-mailbox-removal/mailbox-removal.ts"
  - "packages/sdk/src/entities/crm/namespace.ts"
  - "packages/sdk/src/macro.ts"
  - "packages/sdk/src/utils/verbs.ts"
  - "postmortems/2026/2026-12-10-pr809-delete-companies-and-people-into-the-crm-trash.md"
  - "services/document_storage_service/src/api/swagger.rs"
  - "services/document_storage_service/src/server.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: written
---

# fix(crm): delete companies and people into the CRM Trash

[#809](https://github.com/macro-inc/macro-internal/pull/809).

## Symptom

A team could archive a CRM company or person but never delete one, so duplicates, test records and people who should never have been added stayed in every list and kept answering lookups by domain and address.

## Root cause

CRM had no delete path for a company or person. The only hard delete was the mailbox cleanup's, and the Trash only took what one mailbox added. Its snapshot also left out phones, merge aliases, deal copies and archive domain blocks, and restore left out a person's role and LinkedIn URL although the snapshot kept them, so a removal restored from the Trash came back without them.

## Fix

A deletion is a second kind of CRM Trash entry: preview, commit bound to the preview's revision and a request key, restore by the team's delete role, purge after 30 days. A company takes its people. An optional block of the companies' domains is tagged with the deletion, so restore lifts exactly those blocks and purge keeps them. The snapshot now keeps phones, aliases, deal copies and archive blocks for every Trash entry, and restore brings back role and LinkedIn URL. Restoring a deletion keeps a record CRM has again in the Trash, says why in `conflicts`, and lifts only the restored companies' blocks. A fully restored deletion stays, out of the Trash, so its request key still answers a retry without deleting again. One deletion takes at most 5,000 records, the read under the privacy lock covers only what the revision needs, and a lock wait past the timeout is contention. Records with a discussion are refused until discussions can move to the Trash.

## How it was found

A team asked to delete records outright.

## Prevention

`crates/databases/crm/outbound/src/companies_repo/test/record_deletion.rs` covers the round trip of every snapshotted row, the block's lifetime through restore, purge and an explicit block, the delete role, stale and replayed commits, refusals, and the preview's counts. An independent SQL review measured the pipeline count at 500 records and found it scanned every team's references; it is fenced per record now. Review then found that restoring a deletion dropped the copies CRM had again for good, that a retry after a restore deleted the records again, that restore lost role and LinkedIn URL, and that the privacy lock covered reads the revision does not need and waits that surfaced as storage errors. Each has a test there that fails without its fix, and the shared fixture now sets role and LinkedIn URL so every round-trip test covers them.

## Prior art

- [#740](https://github.com/macro-inc/macro-internal/pull/740): the Trash snapshot must carry what restore needs; this adds phones, aliases, deal copies and archive blocks.
- [#14722](https://github.com/macro-inc/macro/pull/14722): block rows carry their provenance (`archive_company_id`) so each source has its own lifetime; deletion blocks get `removal_id` the same way.
- [#13958](https://github.com/macro-inc/macro/pull/13958): a restore must undo every side effect of what it reverses, domain blocks included.
- [#553](https://github.com/macro-inc/macro-internal/pull/553): read viewers before a SQL-only write and send `Deleted` after it.
- [#12712](https://github.com/macro-inc/macro/pull/12712): rows other features file under a removed record's id need an explicit cleanup; purge-time cleanup is left for the follow-up.
