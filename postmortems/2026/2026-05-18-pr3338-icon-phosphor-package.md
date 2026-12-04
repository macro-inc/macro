---
pr: 3338
title: "fix(ui): icon / phosphor package"
date: 2026-05-18
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/ChatWithAgentButton.tsx"
  - "js/app/packages/app/component/DevStatusBar.tsx"
  - "js/app/packages/app/component/EntityModal/MoveToProjectView.tsx"
  - "js/app/packages/app/component/FatalError.tsx"
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/PropertyDisplayControl.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterProperty.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterPropertyPill.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueDateMulti.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueEntity.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueNumberMulti.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueSelectMulti.tsx"
  - "js/app/packages/app/component/TeamInviteAcceptance.tsx"
  - "js/app/packages/app/component/app-sidebar/invite-modal.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/auth/EmailForm.tsx"
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/auth/LoginOptions.tsx"
  - "js/app/packages/app/component/auth/Signup.tsx"
  - "js/app/packages/app/component/auth/VerifyForm.tsx"
  - "js/app/packages/app/component/command/CommandItem.tsx"
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
  - "js/app/packages/app/component/interactive-onboarding/MobileWebSignupSent.tsx"
  - "js/app/packages/app/component/interactive-onboarding/MobileWebWelcome.tsx"
  - "js/app/packages/app/component/interactive-onboarding/components-lib.tsx"
  - "js/app/packages/app/component/interactive-onboarding/components/MockAppChrome.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/choose-plan.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/command-k.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/composers-preview.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/create-entity.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/invite-team.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/launch.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/review-pay.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/sidebar-nav.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/team-choice.tsx"
  - "js/app/packages/app/component/mobile/MobileDock.tsx"
  - "js/app/packages/app/component/mobile/MobileSearch.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/NewCallButton.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/empty-states.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/group-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/sort-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/sort-options.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-create-button.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-mobile-create-button.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/TaskListHeader.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/list-property-value.tsx"
  - "js/app/packages/app/component/paywall/PaywallComponent.tsx"
  - "js/app/packages/app/component/settings/MobileApp.tsx"
  - "js/app/packages/app/component/settings/SettingsButton.tsx"
  - "js/app/packages/app/component/settings/Team.tsx"
  - "js/app/packages/app/component/side-panel/SidePanel.tsx"
  - "js/app/packages/app/component/split-layout/SplitButtons.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitDrawer.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitFileMenu.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
  - "js/app/packages/app/component/teams/TierSelect.tsx"
  - "js/app/packages/app/util/favicon.ts"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingSectionShell.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingSplitHeader.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingTranscriptColumn.tsx"
  - "js/app/packages/block-call/component/CallTranscript.tsx"
  - "js/app/packages/block-canvas/component/CanvasController.tsx"
  - "js/app/packages/block-canvas/component/CanvasRenderer.tsx"
  - "js/app/packages/block-canvas/component/Loading.tsx"
  - "js/app/packages/block-canvas/component/ToolBar.tsx"
  - "js/app/packages/block-canvas/component/TopBar.tsx"
  - "js/app/packages/block-canvas/component/ZoomWidget.tsx"
  - "js/app/packages/block-canvas/component/nodes/DSSMedia.tsx"
  - "js/app/packages/block-channel/component/Compose.tsx"
  - "js/app/packages/block-channel/component/Top.tsx"
  - "js/app/packages/block-chat/component/Chat.tsx"
  - "js/app/packages/block-chat/component/TopBar.tsx"
  - "js/app/packages/block-code/component/TopBar.tsx"
  - "js/app/packages/block-email/component/AttachMenu.tsx"
  - "js/app/packages/block-email/component/AttachmentPill.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/BottomReplyButtons.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
  - "js/app/packages/block-email/component/EmailPropertiesModal.tsx"
  - "js/app/packages/block-email/component/MessageActions.tsx"
  - "js/app/packages/block-email/component/TopBar.tsx"
  - "js/app/packages/block-email/component/compose/ComposeToolbar.tsx"
  - "js/app/packages/block-email/component/date-selector.tsx"
  - "js/app/packages/block-email/component/email-date-selector.tsx"
  - "js/app/packages/block-image/component/TopBar.tsx"
  - "js/app/packages/block-md/component/CollabStatus.tsx"
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/block-md/component/DispatchAgentMenu.tsx"
  - "js/app/packages/block-md/component/FindAndReplace.tsx"
  - "js/app/packages/block-md/component/FormatTools.tsx"
paths_total: 386
severity: user-facing
source: enriched
---

# fix(ui): icon / phosphor package

[#3338](https://github.com/macro-inc/macro/pull/3338), merged 2026-05-18.

## Symptom

_not recorded_

## Root cause

Icon consumers imported from the older icon package path.

## Fix

Update icon imports across the web app to use the `@icon` alias. For example, `ChatWithAgentButton.tsx` now resolves the animated star from `@icon/wide-star`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3328](https://github.com/macro-inc/macro/pull/3328): Previously unified icon imports across many of the same components.
