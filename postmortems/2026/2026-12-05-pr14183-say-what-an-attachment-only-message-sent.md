---
pr: 14183
title: "fix(notifications): say what a message of only attachments sent"
date: 2026-12-05
area: "notifications"
crates:
  - "web"
  - "channels"
  - "email_formatting"
  - "graphql_notification"
  - "model_notifications"
  - "notification_service"
  - "notification_sandbox"
  - "sdk"
  - "soup_sync_stream"
  - "static_assets"
paths:
  - "apps/web/src/features/dynamic-ui/core/message-row.test.ts"
  - "apps/web/src/features/dynamic-ui/core/message-row.ts"
  - "apps/web/src/features/entity/utils/notification.ts"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/utils.test.ts"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/utils.ts"
  - "apps/web/src/features/notifications-inbox/AGENTS.md"
  - "apps/web/src/features/notifications-inbox/browser-test/message-previews.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/primitives/describe-row.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/describe-row.ts"
  - "apps/web/src/features/notifications/notification-metadata.ts"
  - "apps/web/src/features/notifications/tests/notification-platform.test.ts"
  - "apps/web/src/lib/queries/channel/unread-cache.test.ts"
  - "apps/web/src/lib/queries/notification/graphql/map-notification.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/channelMentionMetadataAllOfAttachmentKinds.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/channelMentionMetadataAllOf.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/channelMessageSendMetadataAllOfAttachmentKinds.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/channelMessageSendMetadataAllOf.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/channelReplyMetadataAllOfAttachmentKinds.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/channelReplyMetadataAllOf.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/messageAttachmentKind.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-notification/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "crates/channels/src/domain/events.rs"
  - "crates/channels/src/domain/message_delivery.rs"
  - "crates/channels/src/domain/message_delivery/test.rs"
  - "crates/channels/src/domain/models.rs"
  - "crates/channels/src/domain/models/test.rs"
  - "crates/channels/src/domain/side_effects.rs"
  - "crates/channels/src/domain/side_effects/test/agent_dm.rs"
  - "crates/channels/src/domain/side_effects/test/interactions.rs"
  - "crates/channels/src/domain/side_effects/test/mention_fallback.rs"
  - "crates/channels/src/domain/side_effects/test.rs"
  - "crates/channels/src/outbound/notification_sender.rs"
  - "crates/channels/src/outbound/notification_sender/test.rs"
  - "crates/email_formatting/src/test.rs"
  - "crates/graphql_notification/src/mutations/test.rs"
  - "crates/graphql_notification/src/notification_event.rs"
  - "crates/graphql_notification/src/objects/test.rs"
  - "crates/model_notifications/AGENTS.md"
  - "crates/model_notifications/src/lib.rs"
  - "crates/model_notifications/src/metadata/attachment_preview.rs"
  - "crates/model_notifications/src/metadata.rs"
  - "crates/model_notifications/src/metadata/test.rs"
  - "crates/soup_sync_stream/src/catalog/test/client_queries.json"
  - "packages/sdk/generated/notification/index.ts"
  - "packages/sdk/generated/notification/types.gen.ts"
  - "packages/sdk/specs/notification.json"
  - "services/notification_service/src/api/user_notification/test.rs"
  - "static_assets/schema.graphql"
  - "tooling/notification_sandbox/src/main.rs"
  - "postmortems/2026/2026-12-05-pr14183-say-what-an-attachment-only-message-sent.md"
severity: user-facing
source: written
---

# fix(notifications): say what a message of only attachments sent

[#14183](https://github.com/macro-inc/macro/pull/14183), opened 2026-12-05.

## Symptom

A channel message of only an image showed in the Notifications inbox as the
sender's name and a time with no preview. Builds with #12633 said "Sent an
attachment" whatever was attached, and only for notifications stored after it.

## Root cause

The notification recorded the message's text and, since #12633, a
`has_attachments` flag, but never what was attached. Every surface could only
fall back to a generic word, and a notification stored before the flag read it
as false, so its empty text stayed an empty row.

## Fix

`channels` records each attachment's kind (image, video, voice memo, file) on
the message event and the notification's `attachment_kinds`, and leaves the
kinds out when the message shares something that isn't a file, such as a
channel or a company. Pushes, the
digest (`format_body`), inbox rows, Home cards and message snippets say what
was sent ("Sent an image", "Sent 3 images", "Sent a video", "Sent 2
attachments"). A notification without kinds says "Sent an attachment" when its
flag is set or its message has no text at all, not even a reply quote.

## How it was found

A user report with a screenshot of an inbox of empty rows.

## Prevention

`model_notifications` metadata tests and the `email_formatting` digest test
check each kind's wording and the old-row rule; `describe-row`, inbox `utils`,
`message-row` and `notification-platform` tests check the same on the web.

## Prior art

- [#12633](https://github.com/macro-inc/macro/pull/12633): added `has_attachments` and "Sent an attachment"; old rows without the flag stayed empty and the kind was never recorded.
- [#3140](https://github.com/macro-inc/macro/pull/3140) `postmortems/2026/2026-05-08-pr3140-ios-notification-body-for-attachment-only-channel.md`: the push body needed attachment presence carried through dispatch; the flag was skipped from stored metadata, so the web never saw it.
- [#551](https://github.com/macro-inc/macro/pull/551) `postmortems/2025/2025-12-11-pr551-show-attached-items-for-empty-string.md`: an empty message preview must fall back to an attachment label rather than render blank.
- Pattern: each fix carried a yes/no attachment signal to one more surface; recording the kinds once on the notification serves them all.
