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
source: enriched
---

# fix(runtimes): show machine access requests in the inbox, Home and Settings

[#10232](https://github.com/macro-inc/macro/pull/10232), merged 2026-11-10.

## Symptom

A machine owner did not see an access request in the inbox even though the requester saw it as pending.

## Root cause

The attention query and notification inbox candidate types omitted harness entities. The inbox also had no hydrated entity for a machine notification row.

## Fix

Add harness hydration for attention and by-ID queries, and map the resulting entity to a notification inbox row that opens machine sharing. Surface pending requests in the machine settings UI.

## How it was found

Development checks found the pending request and delivered notification records while the inbox omitted them.

## Prevention

Add attention and harness repository tests under `crates/soup/src/outbound/pg_soup_repo/`, plus inbox decode and pending-request UI tests.

## Prior art

- [#10160](https://github.com/macro-inc/macro/pull/10160): Introduced the requester-side Requested state observed during diagnosis.
