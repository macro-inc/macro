---
pr: 250
title: "fix(email): rank email recipients by blended frecency and local part"
date: 2026-12-08
area: "email"
crates:
  - "web"
  - "graphql_cache_plugin"
  - "email_core"
  - "email_e2e"
  - "email_outbound"
  - "graphql_email"
  - "complete_graph"
  - "cache_core"
  - "cache_turso"
  - "cache_wasm"
  - "macro_db_client"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-2f1ab947f62fbc25b5165087bc357be08ddb656f205a60ddad4890990023648e.json"
  - ".sqlx/query-861dc85bf3f562a9fd21bb35831e887e8881cfc089ba9a569a603df0035510b0.json"
  - ".sqlx/query-a117a526c043c6d399c3b9d5b2e178c4e579f3b9c9874c0f2327fac368a78024.json"
  - ".sqlx/query-ae29a7ef4e8ad3282a313b080f87a65e10da6745c5bf4c75457f578a7197cd6e.json"
  - "Cargo.lock"
  - "apps/web/docs/ios-releases.md"
  - "apps/web/src/features/channel/message-recipients.test.ts"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-view/queries/use-email-participant-suggestions.ts"
  - "apps/web/src/features/email-view/queries/use-email-search-values.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-search-values.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-values.ts"
  - "apps/web/src/features/universal-input/actions.ts"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "apps/web/src/lib/core/context/channels.test.tsx"
  - "apps/web/src/lib/core/context/channels.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/user/recipient-source.ts"
  - "apps/web/src/lib/graphql-cache/people/generated.ts"
  - "apps/web/src/lib/graphql-cache/people/protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/people/protocol.ts"
  - "apps/web/src/lib/graphql-cache/people/test-support.ts"
  - "apps/web/src/lib/queries/contacts/context-facts.test.ts"
  - "apps/web/src/lib/queries/contacts/context-facts.ts"
  - "apps/web/src/lib/queries/contacts/context-publisher.test.ts"
  - "apps/web/src/lib/queries/contacts/context-publisher.ts"
  - "apps/web/src/lib/queries/contacts/context-source.test.tsx"
  - "apps/web/src/lib/queries/contacts/context-source.ts"
  - "apps/web/src/lib/queries/contacts/context-sync.test.tsx"
  - "apps/web/src/lib/queries/contacts/context-sync.ts"
  - "apps/web/src/lib/queries/contacts/directory-list.ts"
  - "apps/web/src/lib/queries/contacts/directory-query.test.tsx"
  - "apps/web/src/lib/queries/contacts/directory-query.ts"
  - "apps/web/src/lib/queries/contacts/directory.test.ts"
  - "apps/web/src/lib/queries/contacts/directory.ts"
  - "apps/web/src/lib/queries/contacts/email-recipient-window.test.ts"
  - "apps/web/src/lib/queries/contacts/host-policy.ts"
  - "apps/web/src/lib/queries/contacts/recipient-exclusions.test.tsx"
  - "apps/web/src/lib/queries/contacts/recipient-source.ts"
  - "apps/web/src/lib/queries/contacts/recipient-window.test.tsx"
  - "apps/web/src/lib/queries/contacts/recipient-window.ts"
  - "apps/web/src/lib/queries/email/keys.ts"
  - "apps/web/src/lib/queries/email/link.ts"
  - "apps/web/src/lib/queries/email/outbox-session.test.ts"
  - "apps/web/src/lib/queries/email/outbox-session.ts"
  - "apps/web/src/lib/queries/email/recipient-scores.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-recipient-scores.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/email-recipient-scores.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test/people.rs"
  - "apps/web/tests/email-e2e/ledger/manifest/network.ts"
  - "crates/email/email/core/Cargo.toml"
  - "crates/email/email/core/src/attachment_access/test.rs"
  - "crates/email/email/core/src/message_source/test.rs"
  - "crates/email/email/core/src/models/contact.rs"
  - "crates/email/email/core/src/models/mod.rs"
  - "crates/email/email/core/src/ports.rs"
  - "crates/email/email/core/src/service/user.rs"
  - "crates/email/email/core/src/service/user/test.rs"
  - "crates/email/email/outbound/src/email_pg_repo.rs"
  - "crates/email/email/outbound/src/email_pg_repo/link.rs"
  - "crates/email/email/outbound/src/email_pg_repo/recipient_scores.rs"
  - "crates/email/email/outbound/src/email_pg_repo/test.rs"
  - "crates/email/email/outbound/src/email_pg_repo/test/link.rs"
  - "crates/email/email/outbound/src/email_pg_repo/test/recipient_scores.rs"
  - "crates/graphql/complete_graph/src/schema/test.rs"
  - "crates/graphql/graphql_email/src/user_objects.rs"
  - "crates/graphql/graphql_email/src/user_query.rs"
  - "crates/graphql/graphql_email/src/user_query/test.rs"
  - "crates/local_cache/cache_core/src/people.rs"
  - "crates/local_cache/cache_core/src/people/name_search.rs"
  - "crates/local_cache/cache_core/src/people/name_search/projection.rs"
  - "crates/local_cache/cache_core/src/people/name_search/reader.rs"
  - "crates/local_cache/cache_core/src/people/name_search/reader/test.rs"
  - "crates/local_cache/cache_core/src/people/schema.json"
  - "crates/local_cache/cache_core/src/people/sql/projection.rs"
  - "crates/local_cache/cache_turso/src/storage/name_search.rs"
  - "crates/local_cache/cache_turso/src/storage/name_search/sql.rs"
  - "crates/local_cache/cache_turso/src/storage/name_search/test.rs"
  - "crates/local_cache/cache_turso/src/storage/people_sql/test/name_index.rs"
  - "crates/local_cache/cache_turso/tests/common/name_search.rs"
  - "crates/local_cache/cache_turso/tests/common/people.rs"
  - "crates/local_cache/cache_turso/tests/people.rs"
  - "crates/local_cache/cache_wasm/src/shell/test/people.rs"
  - "crates/macro_db/macro_db_client/src/user/get_user_name.rs"
  - "crates/macro_db/macro_db_client/src/user/get_user_name/names_with_email.sql"
  - "crates/testing/email_e2e/coverage/entrypoints.tsv"
  - "crates/testing/email_e2e/coverage/functions.toml"
  - "crates/testing/email_e2e/tests/journey_composer.rs"
  - "docs/agent-guide/email.md"
  - "docs/design/disk-backed-contacts.md"
  - "docs/development/android.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: written
---

# fix(email): rank email recipients by blended frecency and local part

[#250](https://github.com/macro-inc/macro-internal/pull/250).

## Symptom

In the email composer's To, Cc, and Bcc fields, typing the start of a frequent correspondent's address local part without `@` (or a single letter) ranked un-emailed directory entries and loosely matching contacts ahead of the person the user emails or messages most, and sometimes omitted an exact local-part match from the 50-row suggestion window when their display name differed from their address. In Mail search filters (`from:`, `to:`, `cc:`, `bcc:`), automated senders (`noreply@`, `notifications@`) were also filtered out of suggestions.

## Root cause

Three gaps across the local contacts ranking path (`cache-core` and `cache-turso`, plus the client DM derivation and server-fallback mirror):

1. `NameSearch::classify` only promoted email-address prefixes (`NameStage::EmailPrefix`) when the query contained `@`. Without `@`, address matches fell to `NameStage::Address` (rank 0) below every name match and were pushed past the 50-row page window.
2. `PeopleMode::Recipient` had no sent-mail correspondence frecency signal (`emailFrecencyMs`) or shared blended relationship scale across email and Macro activity, while `buildContactContextFacts` and `useDmActivityByUserId` treated empty auto-created `direct_message` channels (`latestMessage === null`) as recent interactions from `channel.updatedAt` and credited only the first non-viewer participant of group DMs.
3. Automated-sender filtering was hardcoded on `PeopleMode::Recipient` and `createContactRecipientSource` with no search-option flag to keep automated senders visible in Mail search filters while hiding them in sending pickers.

## Fix

Added a bounded server query (`user.emailRecipientScores`, 2,000 total sent messages across up to 20 owned/delegated inboxes over 2 years, 30-day exponential decay half-life, `To` = 1.0 / `Cc`/`Bcc` = 0.5), added optional `PersonFacts.macroFrecencyMs` and `PersonFacts.emailFrecencyMs` in policy 9, and updated `buildContactContextFacts` and `useDmActivityByUserId` to count only small DMs (`<= 8` participants) with a non-deleted `latestMessage` (crediting every participant by latest message time). Added optional policy-9 `PeopleSearch` fields (`affinityProfile` in `general` | `email` | `command`, `matchLocalPart`, and `excludeAutomated`) backed by projection v4 (`RELATIONSHIP_RANK`, `EMAIL_RANK`, `COMMAND_REL_RANK`, and sparse list-membership `BAND_RANK`), blending email and Macro activity on one 30-day half-life scale across three relationship bands (active collaborators and teammates, passive contacts, strangers) where band precedes strong match tier and literal `Contains` stays below strong matches. Wired email compose, reply/forward, and Universal Input email drafts (`excludeAutomated: true`) plus Mail search filters (`excludeAutomated: false`) to `affinityProfile: 'email'` and `matchLocalPart: true` with server-fallback parity and pre-policy-9 native host compatibility, leaving other surfaces on their existing modes for subsequent cutover steps.

## How it was found

User reports of poor email recipient autocomplete ordering in single-domain workspaces and an internal repro showing an exact address local-part match hidden when its display name differed; reproduced locally on a synthetic workspace before implementing.

## Prevention

Added unit, differential storage, N→2N VM-step cost, JS safe-integer, Wasm ABI, Postgres integration, and web call-site tests covering blended `email` / `general` / `command` profiles, 3-band priority edges (active collaborators and quiet teammates ahead of exact-name strangers; exact-name strangers ahead of active `Contains` matches), empty and small-group DM derivation, automated-sender visibility in Mail search vs hiding in composer pickers, non-moved mode isolation, and pre-policy-9 host fallback, including frozen policy 5 to 8 native request contracts that fail the directory and context publisher tests if an installed app is sent a search or fact it cannot read (`crates/local_cache/cache_core/src/people/name_search/reader/test.rs`, `crates/local_cache/cache_turso/src/storage/name_search/test.rs`, `crates/local_cache/cache_wasm/src/shell/test/people.rs`, `crates/email/email/outbound/src/email_pg_repo/test/recipient_scores.rs`, `apps/web/src/lib/queries/contacts/context-facts.test.ts`, `apps/web/src/lib/queries/contacts/directory.test.ts`, `apps/web/src/lib/queries/contacts/context-publisher.test.ts`, `apps/web/src/lib/queries/contacts/email-recipient-window.test.ts`, `apps/web/src/features/email-view/queries/use-email-search-values.test.ts`).

## Prior art

- [#11135](https://github.com/macro-inc/macro/pull/11135) (`postmortems/2026/2026-11-18-pr11135-find-people-by-their-email-address-in-local-search.md`): added `NameStage::Address` at rank 0 over `email_lower`, leaving `@`-less local-part matches behind all name matches.
- [#11184](https://github.com/macro-inc/macro/pull/11184) (`postmortems/2026/2026-11-18-pr11184-rank-people-you-message-above-name-matched.md`): policy 6 lifted people with positive `lastInteractionMs` above unmessaged name matches.
- [#11240](https://github.com/macro-inc/macro/pull/11240) (`postmortems/2026/2026-11-18-pr11240-rank-people-you-never-messaged-after-your-own.md`): kept `lastInteractionMs` DM-only so Cmd+K never promotes email-only correspondents above the viewer's own entities.
- [#11702](https://github.com/macro-inc/macro/pull/11702) and [#11942](https://github.com/macro-inc/macro/pull/11942): policies 7 and 8 added `listPriority` interleaving and continuation reachability in `NameSearchRead`.
- [#11705](https://github.com/macro-inc/macro/pull/11705) (`postmortems/2026/2026-11-21-pr11705-list-a-typed-teammate-first-when-the-server-lists.md`): added client-side `namedBy` page-1 ranking on the server-fallback path.
- [#8799](https://github.com/macro-inc/macro/pull/8799) and [#11394](https://github.com/macro-inc/macro/pull/11394): `RecipientSelector` exact-address ranking, automated-address filtering, and precomputed option fields.
- [#13889](https://github.com/macro-inc/macro/pull/13889) (`postmortems/2026/2026-12-04-pr13889-decide-a-teammate-dm-by-one-rule-everywhere.md`): unified DM partner derivation across `DirectoryChannel` consumers.
