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
source: backfilled
---

# fix(web): handle floating promises in soup, commands, entities and channels

[#8259](https://github.com/macro-inc/macro/pull/8259), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

`apps/web` has 593 `typescript/no-floating-promises` violations, and each dropped rejection becomes an unhandled rejection. We're fixing them rather than suppressing them, then enforcing the rule. This PR is 3 of 4, after #8257 and #8258; the lint-enabling PR merges last.

This PR fixes 125 violations in `features/next-soup`, `command`, `entity`, `channel`, `channels-view`, `notifications`, `auth`, `team-invitations` and `sharing` (43 files).

## Fix

The decision order matches #8257:

1. `await` or `return` it.
2. Otherwise, a single `.catch` reporting through `Telemetry.error` or an existing toast.
3. `void` only when the promise can't reject.

Each feature gets a small module-level `report…Error` helper with its own Telemetry `surface`, so `.catch` sites stay one line.

Counts in this PR: `await` 11 (6 in tests), `return` 0, `.catch` 55, `void` 48, restructured 11.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/GithubReauthenticationPrompt.test.tsx`
- `apps/web/src/features/channel/Channel/tests/create-channel-message-actions.test.ts`
- `apps/web/src/features/next-soup/search-navigation-readers.test.tsx`

## Prior art

_not recorded_
