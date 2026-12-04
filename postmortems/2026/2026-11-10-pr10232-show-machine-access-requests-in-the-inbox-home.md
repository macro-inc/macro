---
pr: 10232
title: "fix(runtimes): show machine access requests in the inbox, Home and Settings"
date: 2026-11-10
area: "runtimes"
crates:
  - "cache-core"
  - "client"
  - "graphql_common"
  - "graphql_soup"
  - "graphql_work_feed"
  - "models_soup"
  - "notification_inbox"
  - "sdk"
  - "soup"
  - "soup_filter_projection"
  - "web"
  - "work_feed"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/features/channel/Attachments/attachment-utils.ts"
  - "apps/web/src/features/entity/extractors-property/entity-key-properties.tsx"
  - "apps/web/src/features/entity/extractors/entity-title.tsx"
  - "apps/web/src/features/entity/types/entity.ts"
  - "apps/web/src/features/entity/utils/shared.ts"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/work-feed/core/work-feed.ts"
  - "apps/web/src/features/home/work-feed/home-scope.ts"
  - "apps/web/src/features/home/work-feed/queries/decode.ts"
  - "apps/web/src/features/next-soup/filters/inbox-filters.ts"
  - "apps/web/src/features/next-soup/filters/query-filters.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications-inbox/open-notification-in-split.ts"
  - "apps/web/src/features/notifications-inbox/queries/decode.test.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/property/editors/selectors/entityUtils.ts"
  - "apps/web/src/features/property/tags/entityTagging.ts"
  - "apps/web/src/features/property/utils/entityConversion.ts"
  - "apps/web/src/features/runtime-sharing/core/pending-requests.test.ts"
  - "apps/web/src/features/runtime-sharing/core/pending-requests.ts"
  - "apps/web/src/features/runtime-sharing/queries/pending-requests.ts"
  - "apps/web/src/features/settings/Harness.test.tsx"
  - "apps/web/src/features/settings/Harness.tsx"
  - "apps/web/src/features/settings/MobileSettingsSheet.tsx"
  - "apps/web/src/features/settings/components/connected-runtimes-section.tsx"
  - "apps/web/src/features/settings/components/machines-request-badge.tsx"
  - "apps/web/src/features/settings/components/pending-requests-section.test.tsx"
  - "apps/web/src/features/settings/components/pending-requests-section.tsx"
  - "apps/web/src/features/settings/components/settings-sidebar.tsx"
  - "apps/web/src/lib/core/component/EntityIcon.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "apps/web/src/lib/core/component/TopBar/linkShare.ts"
  - "apps/web/src/lib/core/internal/trackBlockOpened.ts"
  - "apps/web/src/lib/graphql-cache/generated/entity-resolver-schema.ts"
  - "apps/web/src/lib/i18n/locales/en/runtime-sharing.ts"
  - "apps/web/src/lib/queries/access-requests/requests.ts"
  - "apps/web/src/lib/queries/properties/entity.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "apps/web/src/lib/queries/soup/recently-viewed.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/soupHarness.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/soupItem.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/soupItemOneOfTwonine.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/soupItemOneOfTwonineTag.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "apps/web/src/lib/service-clients/service-storage/itemType.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/client/cache-core/src/meta/test.rs"
  - "crates/graphql_common/src/entity_type.rs"
  - "crates/graphql_soup/src/objects.rs"
  - "crates/graphql_work_feed/src/inputs.rs"
  - "crates/models_soup/AGENTS.md"
  - "crates/models_soup/src/harness.rs"
  - "crates/models_soup/src/item.rs"
  - "crates/models_soup/src/lib.rs"
  - "crates/notification_inbox/AGENTS.md"
  - "crates/notification_inbox/src/domain/policy.rs"
  - "crates/soup/AGENTS.md"
  - "crates/soup/fixtures/attention_harnesses.sql"
  - "crates/soup/src/domain/service.rs"
  - "crates/soup/src/inbound/toolset/list_entities.rs"
  - "crates/soup/src/outbound/pg_soup_repo.rs"
  - "crates/soup/src/outbound/pg_soup_repo/attention.rs"
  - "crates/soup/src/outbound/pg_soup_repo/attention/query.sql"
  - "crates/soup/src/outbound/pg_soup_repo/attention/test.rs"
  - "crates/soup/src/outbound/pg_soup_repo/harness.rs"
  - "crates/soup/src/outbound/pg_soup_repo/harness/test.rs"
  - "crates/soup_filter_projection/src/lib.rs"
  - "crates/work_feed/src/domain/models.rs"
  - "crates/work_feed/src/domain/policy/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/settings.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(runtimes): show machine access requests in the inbox, Home and Settings

[#10232](https://github.com/macro-inc/macro/pull/10232), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

On dev, Wolf asked for access to Eric's machine `big-pickle`; Wolf saw "Your access: Requested", Eric saw nothing. Read-only checks on dev:

- The request row exists: `entity_access_request` `01a1c6ae-…68` (harness `f689bf3c-…8f`, requester wolf, `pending`, 2026-11-10 18:18Z), and its outbox event was delivered 2 s later.
- The notification exists: `notification` `entity_access_requested` on `harness`, with a `user_notification` for Eric (`unseen`, `sent = false`).
- No push: Eric has no registered device on dev. The connection-gateway fan-out ran (trace `8e8ac5e04e27fa1bebac7bad9708623b`), but a toast only shows to someone online.
- The inbox never lists it. The attention candidate query (`crates/soup/.../attention/query.sql`) gates by entity type and had no `harness` case (`ELSE FALSE`). `notification_inbox::CANDIDATE_TYPES` didn't include it either, and inbox rows need a Soup-hydrated entity, which a runtime didn't have. So every runtime access notification (request, grant, removal) was dropped.

No feature flag is involved. Dev's web build has #10160: Wolf's "Requested" state ships with it.

## Fix

The runtime becomes an attention-only Soup kind, the way CRM records are: it is a candidate only through the notifications filed under it, and it has no list of its own.

```
user_notification (harness) ─▶ attention query: harness gate ─▶ by-ids leg ─▶ SoupItem::Harness
   ─▶ GraphqlSoupHarness ─▶ web HarnessEntity ─▶ inbox row ─click─▶ newest notification's handler
   ─▶ Settings → Machines, that machine pointed out, Share open for a request
```

Visibility: the viewer owns the machine, or shares a team with it or its owner. Runtimes are only ever shared among teammates (`require_teammate`), so this covers the owner, everyone who asked, and everyone whose access was removed. Deleted machines are left out.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications-inbox/queries/decode.test.ts`
- `apps/web/src/features/runtime-sharing/core/pending-requests.test.ts`
- `apps/web/src/features/settings/Harness.test.tsx`
- `apps/web/src/features/settings/components/pending-requests-section.test.tsx`

## Prior art

_not recorded_
