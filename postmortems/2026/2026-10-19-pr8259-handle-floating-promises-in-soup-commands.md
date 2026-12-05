---
pr: 8259
title: "fix(web): handle floating promises in soup, commands, entities and channels"
date: 2026-10-19
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/auth/GithubReauthenticationPrompt.test.tsx"
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/LivekitJsCallController.ts"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDropZone.tsx"
  - "apps/web/src/features/channel/Channel/create-channel-find-bar.ts"
  - "apps/web/src/features/channel/Channel/create-channel-hotkeys.ts"
  - "apps/web/src/features/channel/Channel/tests/create-channel-message-actions.test.ts"
  - "apps/web/src/features/channel/Input/DropZone.tsx"
  - "apps/web/src/features/channel/Input/create-input-commands.ts"
  - "apps/web/src/features/channel/Input/create-input-view.ts"
  - "apps/web/src/features/channel/StandaloneThread/Replies.tsx"
  - "apps/web/src/features/channel/Thread/create-thread-hotkeys.ts"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/entity/bulk-edit/BulkMoveToProjectView.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-actions.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-content.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-row.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-stacks.tsx"
  - "apps/web/src/features/entity/extractors/entity-email-participants.tsx"
  - "apps/web/src/features/entity/queries/dss.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/actions/make-move-to-project-action.ts"
  - "apps/web/src/features/next-soup/actions/make-remove-from-project-action.ts"
  - "apps/web/src/features/next-soup/actions/make-rename-action.ts"
  - "apps/web/src/features/next-soup/actions/use-block-entity-commands.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.ts"
  - "apps/web/src/features/next-soup/search-navigation-readers.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/FolderDropZone.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-ask-ai-button.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-file-dropzone.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/components/Playground.tsx"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/notifications/notification-source.ts"
  - "apps/web/src/features/notifications/use-notification-updates.ts"
  - "apps/web/src/features/sharing/native-share-sheet/NativeShareSheet.tsx"
  - "apps/web/src/features/team-invitations/invite-modal.tsx"
severity: user-facing
source: enriched
---

# fix(web): handle floating promises in soup, commands, entities and channels

[#8259](https://github.com/macro-inc/macro/pull/8259), merged 2026-10-19.

## Symptom

Frontend lint reported 125 floating promises in the affected features, leaving rejections unhandled at those call sites.

## Root cause

Async calls such as `onSuccessfulAuth()` in `EmailAuth.tsx` were started without being awaited, returned, or given an error handler.

## Fix

Await or return promises where callers can own them. Report remaining failures through existing toasts or feature-specific `Telemetry.error` handlers across the affected web modules.

## How it was found

The PR body records the `typescript/no-floating-promises` lint counts.

## Prevention

No new regression test added.

## Prior art

- [#8257](https://github.com/macro-inc/macro/pull/8257): established the handling order used in this lint cleanup.
