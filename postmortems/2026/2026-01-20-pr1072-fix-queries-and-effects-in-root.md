---
pr: 1072
title: "fix(auth): fix queries and effects in root"
date: 2026-01-20
area: "auth"
crates: []
paths:
  - "js/app/packages/app/component/FileDropZoneModal.tsx"
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/auth/Shared.tsx"
  - "js/app/packages/app/component/command/KonsoleItem.tsx"
  - "js/app/packages/app/component/dock/QuickAccess.tsx"
  - "js/app/packages/app/component/paywall/PaywallComponent.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
  - "js/app/packages/block-channel/component/BaseInput.tsx"
  - "js/app/packages/block-channel/component/Block.tsx"
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/block-channel/component/Message/MessageReactions.tsx"
  - "js/app/packages/block-channel/component/Message/actions.ts"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/block-channel/component/ParticipantManager.tsx"
  - "js/app/packages/block-channel/component/Top.tsx"
  - "js/app/packages/block-channel/signal/attachment.ts"
  - "js/app/packages/block-channel/signal/channel.ts"
  - "js/app/packages/block-channel/signal/reactions.ts"
  - "js/app/packages/block-channel/signal/typing.ts"
  - "js/app/packages/block-chat/component/NameMenu.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/CollapsedMessage.tsx"
  - "js/app/packages/block-email/component/ComposeEmailInput.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
  - "js/app/packages/block-email/component/MessageActions.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/block-email/component/createEmailFormState.ts"
  - "js/app/packages/block-md/comments/CommentMargin.tsx"
  - "js/app/packages/block-md/comments/commentStore.ts"
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/block-md/component/MarkdownCollabProvider.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/block-md/component/MarkdownPopup.tsx"
  - "js/app/packages/block-md/component/TemplateSelector.tsx"
  - "js/app/packages/block-pdf/signal/permissions.ts"
  - "js/app/packages/block-pdf/signal/save.ts"
  - "js/app/packages/block-pdf/store/comments/freeComments.ts"
  - "js/app/packages/block-pdf/store/comments/highlightComments.ts"
  - "js/app/packages/block-pdf/store/commentsResource.ts"
  - "js/app/packages/block-pdf/store/placeables.ts"
  - "js/app/packages/core/auth/index.ts"
  - "js/app/packages/core/auth/license.ts"
  - "js/app/packages/core/auth/logout.ts"
  - "js/app/packages/core/auth/persist.ts"
  - "js/app/packages/core/auth/types.ts"
  - "js/app/packages/core/auth/useAuth.ts"
  - "js/app/packages/core/collab/comments/Comment.tsx"
  - "js/app/packages/core/component/AccessErrorViews/Unauthorized.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DiffInsert.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/dom-factory/diff-factory.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/diff/diffPlugin.ts"
  - "js/app/packages/core/component/LiveIndicators.tsx"
  - "js/app/packages/core/component/Properties/component/modal/CreatePropertyModal.tsx"
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
  - "js/app/packages/core/component/UserTooltip.tsx"
  - "js/app/packages/core/constant/ABTest.tsx"
  - "js/app/packages/core/context/user.ts"
  - "js/app/packages/core/user/index.ts"
  - "js/app/packages/core/user/organization.ts"
  - "js/app/packages/core/util/cookies.ts"
  - "js/app/packages/core/util/sort.ts"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
  - "js/app/packages/notifications/components/BrowserNotificationModal.tsx"
  - "js/app/packages/queries/auth/index.ts"
  - "js/app/packages/queries/auth/organization.ts"
  - "js/app/packages/queries/auth/user-info.ts"
  - "js/app/packages/queries/history/history.ts"
  - "js/app/packages/service-clients/service-auth/client.ts"
  - "js/app/packages/service-clients/service-storage/projects.ts"
severity: user-facing
source: enriched
---

# fix(auth): fix queries and effects in root

[#1072](https://github.com/macro-inc/macro/pull/1072), merged 2026-01-20.

## Symptom

The app could load its routes before the latest authentication state was available, affecting paywall state.

## Root cause

Authentication and user data were read through separate hooks, and route initialization was not consistently sequenced after the user-info query.

## Fix

`Root.tsx` prefetches user info before loading the router and provides shared user data through `UserContextProvider`. Route and layout consumers use the centralized auth state, and login refreshes the user-info query.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
