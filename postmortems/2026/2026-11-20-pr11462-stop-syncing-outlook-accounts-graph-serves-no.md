---
pr: 11462
title: "fix(email): stop syncing Outlook accounts Graph serves no mailbox for"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "email_api_client"
  - "email_db_client"
  - "email_service"
  - "graphql_email"
  - "macro_db_client"
  - "models_email"
  - "outlook_emulator"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-00c2cabd2c799e097f62719caa714caf0e8a6e714119f1c4a2598fcdea3d4442.json"
  - ".sqlx/query-23b7ba0cc2e7af2ca4a2aed45109dddd2e259ce98bf113a08fb03d5f382c268b.json"
  - ".sqlx/query-2e8896719bc65e254bd2907a485ee70714bf302c365d682052b8b15991514dd1.json"
  - ".sqlx/query-34020f6a0ae7942e890ed4cd1ffe58df7123b878f6b9fba71c9ae34872d7cce2.json"
  - ".sqlx/query-3a6325fd1d62d1a74eec1b52206439cc0f5f96e1bdf989f583eadb8a083ed67f.json"
  - ".sqlx/query-3f1aef90897ec0f3af79473085390bc4c0f2745c02b441bf9ee84393b5638187.json"
  - ".sqlx/query-479aac83481b37e19968b0e136802b429f2cc0c7f4888c17e718155e69fe7f58.json"
  - ".sqlx/query-4ed0de741a668b6a00bdc5c4e1ce136726f3a25580821e8a2a0f2959e1470223.json"
  - ".sqlx/query-59642dd3360907d80d0b6f168ea70d4a7bde2c4641b1539a995af36627f52ea7.json"
  - ".sqlx/query-71fc3e27113da152438ff1884929ec7648538043b896f1ae5f94c233deb1ec9e.json"
  - ".sqlx/query-7906f4e08658874e95d1ec4591545bbd296a73e215e1412080e1443b3f54d874.json"
  - ".sqlx/query-83688df362b7935ba8650b0e54c4345d73ef4ca86a3bd8865554ae024fb3b303.json"
  - ".sqlx/query-861cab0da78e3e940b037615d1e6db61be05f32ff8abd8f38a4a4a1fd7465457.json"
  - ".sqlx/query-883ffccbd492834caa0864b9adc1537496901f2278f66d80a1178d53410e227b.json"
  - ".sqlx/query-96c9c1bc6a5afcae731d5d0b831ed07881747ef9620fd7dbe57c9b5db37ea110.json"
  - ".sqlx/query-9d8a02332832c15aa6a67167e75089ca0e25c3e1d548e5026e152af78c17122a.json"
  - ".sqlx/query-9f8696c707ef789591435d9bf1ae1120fc5a9e745a78a4b1934f9a6678ebd593.json"
  - ".sqlx/query-ad5e53fcec7c52d1c59935a4e2ee1ae051c9d958150083b395dd76863accb9d0.json"
  - ".sqlx/query-d69d4bcf1fb3056ab66dab918b31b7e0752433133da98e44f0cc2e295acfe52e.json"
  - ".sqlx/query-e8971839b81f508b4a63fe31fcd5531ece79632eafb5dec077e5409ecefebc03.json"
  - ".sqlx/query-eea2fa268f4484c8da634d897f0de7ccd978179f0580ccab086516eda99131c7.json"
  - ".sqlx/query-ff591e9b8f49cde5708202993c00c23751a927790cc43c7f8187228745c397e3.json"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/features/settings/connections/integration-items.tsx"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/syncStatus.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/catalog.rs"
  - "crates/email/src/domain/mailbox/commands/test.rs"
  - "crates/email/src/domain/mailbox/progress.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/domain/models/link.rs"
  - "crates/email/src/domain/models/link/test.rs"
  - "crates/email/src/domain/service/user/test.rs"
  - "crates/email/src/outbound/email_pg_repo/link.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/commands.rs"
  - "crates/email/src/outbound/mailbox_pg/commands/test.rs"
  - "crates/email/src/outbound/mailbox_pg/contacts.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test.rs"
  - "crates/email/src/outbound/mailbox_pg/progress.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email/src/outbound/mailbox_pg/settings.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_pacing.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_reads.rs"
  - "crates/email/src/outbound/mailbox_pg/test/live_pass.rs"
  - "crates/email/src/outbound/mailbox_pg/test/no_mailbox.rs"
  - "crates/email/src/outbound/mailbox_pg/test/outlook_import.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "crates/email/src/outbound/mailbox_pg/watches.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/domain/models/provider.rs"
  - "crates/email_api_client/src/domain/ports/mailbox.rs"
  - "crates/email_api_client/src/domain/service/mailbox.rs"
  - "crates/email_api_client/src/outbound/outlook/messages.rs"
  - "crates/email_db_client/src/links/get.rs"
  - "crates/graphql_email/src/user_objects.rs"
  - "crates/macro_db_client/migrations/20261119085012_outlook_mailbox_unavailable.down.sql"
  - "crates/macro_db_client/migrations/20261119085012_outlook_mailbox_unavailable.up.sql"
  - "crates/macro_db_client/migrations/20261119094216_outlook_mailbox_unavailable_statistics.down.sql"
  - "crates/macro_db_client/migrations/20261119094216_outlook_mailbox_unavailable_statistics.up.sql"
  - "crates/models_email/src/email/api/link.rs"
  - "crates/outlook_emulator/src/test.rs"
  - "crates/outlook_emulator/src/test/drafts.rs"
  - "crates/outlook_emulator/src/test/faults.rs"
  - "crates/outlook_emulator/src/test/mail.rs"
  - "crates/outlook_emulator/src/test/sync.rs"
  - "docs/runbooks/outlook-sync.md"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "services/email_service/src/api/email/links/list.rs"
  - "services/email_service/src/mailbox_sync_worker/test.rs"
  - "services/email_service/src/outbound/email_api/microsoft.rs"
  - "services/email_service/src/outbound/inbox_catalog.rs"
  - "services/email_service/src/outbound/mailbox_init.rs"
  - "services/email_service/src/outbound/mailbox_init/test.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(email): stop syncing Outlook accounts Graph serves no mailbox for

[#11462](https://github.com/macro-inc/macro/pull/11462), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

When Microsoft serves no mailbox for an Outlook account (no Exchange Online licence, an inactive or deleted mailbox, one hosted on premises), Graph answers 404 to every mailbox call: the folders, categories, contact folders and subscription creation. Sync treated each answer as an ordinary failure of that one unit of work and retried it on its own backoff, so such a link kept every Outlook loop busy around the clock: folder discovery every 5 minutes, subscription upkeep, settings, contacts, a steady stream of refused Graph requests for an account that cannot sync. Its owner saw the inbox as "Syncing…" forever, with nothing saying why.

## Fix

- **Detection.** Folder discovery now reads the well-known Inbox first (`OutlookApiClientRepository::folders`). Every mailbox has an Inbox, so a 404 there means the account has no mailbox Graph serves. `folders` returns it as `MailFolderCatalog::NoMailbox` with Graph's error code, a typed result like `ContactFolderCatalog`, not a new `EmailApiError` variant. Any other failure at the Inbox, 5xx included, stays the provider error it was and is retried as before.
- **The mark.** Discovery records it on the link (`email_links.mailbox_unavailable_at`, a new nullable column). Every Outlook claim except the folder catalog's skips a marked link (`l.mailbox_unavailable_at IS NULL`, beside the existing `needs_reauth` filters): folder streams, message reads, contacts and photos, drafts, commands, settings and subscription upkeep.
- **The probe.** Discovery stays claimed and looks again after waiting as long as the link has been marked: 30 s at first, at most 12 h, the subscription renewal cadence. Probes double apart without a counter column.
- **Clearing.** The catalog commit that finds the mailbox clears the mark. It also makes the link's folder and contacts streams, settings work and subscription upkeep due at once, with the upkeep's failure count reset and its revision bumped, so an upkeep run that held its lease meanwhile can't put its old wait back. A reconnect clears the mark too. When it keeps the same grant, which starts no new generation, it also makes that work and discovery due in its own transaction.
- **Settings.** The inbox's sync status is the new `MAILBOX_UNAVAILABLE` (REST `SyncStatus`, GraphQL `GraphqlEmailSyncStatus`, the domain's `EmailSyncStatus`), ranked after `NEEDS_REAUTH`. Settings › Email shows "No Outlook mailbox for this account" in the failure colour, and the Integrations row asks for attention, as for reauthorization. Reconnect stays for reauthorization only: reconnecting cannot give the account a mailbox.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
