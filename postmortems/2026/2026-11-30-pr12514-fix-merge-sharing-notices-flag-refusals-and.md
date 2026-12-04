---
pr: 12514
title: "fix(crm): fix merge sharing notices, flag refusals and dialog close"
date: 2026-11-30
area: "crm"
crates:
  - "crm"
  - "graphql_notification"
  - "graphql_notification_inbox"
  - "model_notifications"
  - "notification_inbox"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/crm/components/email-policy-rules.test.ts"
  - "apps/web/src/features/crm/components/email-policy-rules.tsx"
  - "apps/web/src/features/crm/queries/merges.test.ts"
  - "apps/web/src/features/crm/queries/merges.ts"
  - "apps/web/src/features/crm/views/email-policy-pages.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.test.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.tsx"
  - "apps/web/src/features/notifications-inbox/components/inbox-row-icon.tsx"
  - "apps/web/src/features/notifications-inbox/core/inbox-filters.test.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-filters.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-row.ts"
  - "apps/web/src/features/notifications-inbox/open-notification-in-split.test.ts"
  - "apps/web/src/features/notifications-inbox/open-notification-in-split.ts"
  - "apps/web/src/features/notifications-inbox/primitives/describe-row.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/describe-row.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-filters.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/decode.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/decode.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-source.test.ts"
  - "apps/web/src/features/notifications/crm-email-sharing-notice.test.ts"
  - "apps/web/src/features/notifications/notification-metadata.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/crmEmailSharingChangeReason.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-notification/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/mergeErrorResponse.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/record_merge.rs"
  - "crates/crm/src/domain/record_merge/service.rs"
  - "crates/crm/src/domain/record_merge/test.rs"
  - "crates/crm/src/inbound/record_merge.rs"
  - "crates/crm/src/outbound/companies_repo/test/record_merge.rs"
  - "crates/crm/src/outbound/record_merge.rs"
  - "crates/crm/src/outbound/record_merge/test.rs"
  - "crates/graphql_notification/src/notification_event.rs"
  - "crates/graphql_notification_inbox/src/inputs.rs"
  - "crates/model_notifications/src/metadata.rs"
  - "crates/model_notifications/src/metadata/test.rs"
  - "crates/notification_inbox/AGENTS.md"
  - "crates/notification_inbox/src/domain/models.rs"
  - "crates/notification_inbox/src/domain/rows.rs"
  - "crates/notification_inbox/src/domain/rows/test.rs"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/notifications.md"
  - "packages/sdk/generated/notification/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/notification.json"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm-merges/merges.ts"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(crm): fix merge sharing notices, flag refusals and dialog close

[#12514](https://github.com/macro-inc/macro/pull/12514), merged 2026-11-30.

## Symptom

CRM merge sharing notices could be absent from Notifications, and people merges could be labeled as company merges. Merge confirmation could also show the wrong availability error or wait long after the server committed.

## Root cause

Sharing notices were filed under a user entity and lacked a row type. Merge code reused the company reason, treated a failed flag check as off, and awaited all list refreshes before returning success.

## Fix

CRM sharing notices now group under the team and resolve to a Notifications row. People merges carry their own reason and history label. The merge gate distinguishes a failed flag lookup from a disabled flag, and `merges.ts` refreshes affected lists after reporting commit success.

## How it was found

Development merge checks found the four issues. One trace showed a 3.5-second commit followed by a 27-second refresh.

## Prevention

`crates/notification_inbox/src/domain/rows/test.rs`, `crates/crm/src/domain/record_merge/test.rs`, and `apps/web/src/features/crm/queries/merges.test.ts` cover notice rows, merge outcomes, and client completion.

## Prior art

None found.
