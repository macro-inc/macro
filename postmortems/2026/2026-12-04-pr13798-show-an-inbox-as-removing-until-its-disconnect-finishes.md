---
pr: 13798
title: "fix(email): show an inbox as removing until its disconnect finishes"
date: 2026-12-04
area: "email"
crates:
  - "email_core"
  - "email_outbound"
  - "email_db_client"
  - "graphql_email"
  - "email_types"
  - "email_service"
  - "web"
  - "docs"
  - "sdk"
paths:
  - ".sqlx/query-f5e6cf03b9244793f0ad2e6fb1d13491e4fa0bcfafd2bdcf6ccbb65cd01b128c.json"
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/email-compose/primitives/draft-transfer-identity.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/email-form-sender.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-form-state.ts"
  - "apps/web/src/features/email-compose/primitives/send-readiness.ts"
  - "apps/web/src/features/email-compose/queries/inbox-source.test.ts"
  - "apps/web/src/features/email-view/components/EmailInboxSelector.tsx"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/email-accounts.ts"
  - "apps/web/src/lib/queries/auth/account-scope.ts"
  - "apps/web/src/lib/queries/auth/account-scope.test.tsx"
  - "apps/web/src/lib/queries/email/link-removal.test.ts"
  - "apps/web/src/lib/queries/email/link-removal.ts"
  - "apps/web/src/lib/queries/email/link-selection.test.tsx"
  - "apps/web/src/lib/queries/email/link.ts"
  - "apps/web/src/lib/queries/email/mail-accounts.ts"
  - "apps/web/src/lib/queries/email/settings.test.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/link.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "apps/web/tests/email-e2e/ledger/manifest/settings.ts"
  - "apps/web/tests/email-e2e/states-settings-remove.spec.ts"
  - "crates/email/email/core/AGENTS.md"
  - "crates/email/email/core/src/mailbox/catalog.rs"
  - "crates/email/email/core/src/mailbox/catalog/test.rs"
  - "crates/email/email/core/src/mailbox/link_manager/deletion.rs"
  - "crates/email/email/core/src/models/link.rs"
  - "crates/email/email/core/src/models/link/test.rs"
  - "crates/email/email/core/src/service/user/test.rs"
  - "crates/email/email/outbound/src/email_pg_repo/link.rs"
  - "crates/email/email/outbound/src/email_pg_repo/test/link.rs"
  - "crates/email/email_db_client/src/links/get.rs"
  - "crates/email/email_db_client/src/links/get/test.rs"
  - "crates/graphql/graphql_email/src/user_objects.rs"
  - "crates/local_cache/soup_filter_cache_adapter/fixtures/web-viewer-inboxes.json"
  - "crates/types/models/email_types/src/email/api/link.rs"
  - "crates/types/models/email_types/src/email/api/link/test.rs"
  - "docs/agent-guide/email.md"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "postmortems/2026/2026-12-04-pr13798-show-an-inbox-as-removing-until-its-disconnect-finishes.md"
  - "services/email_service/src/api/email/links/list.rs"
  - "services/email_service/src/outbound/inbox_catalog.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: written
---

# fix(email): show an inbox as removing until its disconnect finishes

[#13798](https://github.com/macro-inc/macro/pull/13798), pending merge; written 2026-12-04.

## Symptom

Removing an inbox in Settings → Email looked like it did nothing: the row disappeared, then came back as "Disabled" with a Remove button that did nothing when pressed again. Mail and the From, calendar, booking and AI pickers kept offering the inbox, and nothing said when it was finally gone, which for a large mailbox is minutes to hours later.

## Root cause

The server records a removal (`disconnect_requested_at`, then `deleting_at`) and keeps the link until its background teardown deletes it, but `EmailSyncStatus::derive` never read either timestamp, so a removing inbox reported `INACTIVE` like a paused one. The web dropped the row optimistically and skipped the refetch to avoid resurrecting it; the next focus refetch brought it back. Mail's GraphQL account catalog and every links reader treated it as usable, and no client noticed the inbox leaving the list.

## Fix

The domain derives `Removing` first from either timestamp. REST `/email/links` adds `removing: bool` (keeping `sync_status: INACTIVE` for released clients), and GraphQL `syncStatus` gains `REMOVING`. The web's links and Mail account queries leave removing inboxes out of every picker by default. Settings and Mail's account switcher list them as "Removing…" with no actions, and only the tab that successfully started an owned removal announces when that inbox leaves the list. Pending notices and confirmed removal state stay in that tab’s query-client memory and are cleared on sign-in changes. In-flight disconnects stay marked across concurrent refetches until each request settles; successful confirmations also keep older server responses and stale catalogs from offering the inbox again. A send rechecks its captured inbox after saving, so removal during persistence cannot route it through another inbox. The first draft capture retains the inbox and sender address together, including before the first Send; later captures preserve that identity after it leaves the usable catalog. While an owned removal remains, a 30-second REST refetch recovers a missed completion event; it stops when none remain and refreshes Mail’s separate account catalog on completion, draining any older request before starting a fresh one. Delegated removals announce success from the mutation lifecycle even if Settings unmounts.

## How it was found

A user report of a disconnect that seemed not to take effect, then code reading of the disconnect path and the links reads.

## Prevention

`draft-transfer-identity.test.ts` edits after a sender disappears during Send or after the first autosave and checks the real local draft store retains the original inbox and sender address. `email-form-sender.test.ts` verifies retaining a sender does not reset edited reply recipients. `settings.test.ts` delays a catalog response from before completion and verifies a fresh request clears the removing row in both the mounted reader and durable catalog. `account-scope.test.tsx` uses a controlled clock to verify a missed removal event is recovered by the 30-second links refetch, with no polling for shared removals or after all owned removals finish, and one account-catalog refresh when completion is observed.

`link-removal.test.ts` covers own and delegated removals, concurrent pending disconnects and failed-request rollback, old-server refetches, reactive confirmation state, and completion notices confined to the initiating tab and session. `account-scope.test.tsx` verifies a failed disconnect refetches removal state committed by another tab instead of keeping its old rollback snapshot. `email-composer.test.ts` removes an explicit or implicit sender while persistence is pending, checks that nothing sends and text survives, then verifies a retry. A local stack walk covered Settings and Mail; `email/email_db_client/src/links/get/test.rs` and `email/email/outbound/src/email_pg_repo/test/link.rs` cover both inbox reads reporting removal from disconnect through deletion; `email/email/core/src/models/link/test.rs` covers the status precedence.

## Prior art

- [#11313](https://github.com/macro-inc/macro/pull/11313): search hid a disconnecting mailbox only once its purge finished; the fix keyed off `disconnect_requested_at`, the same start of removal this one reads.
- [#7914](https://github.com/macro-inc/macro/pull/7914): made mailbox purges incremental, which is why a removal now spans minutes to hours and needs a visible state.
- [#11449](https://github.com/macro-inc/macro/pull/11449): removed inboxes whose owner's account was gone; the teardown path this status covers.
