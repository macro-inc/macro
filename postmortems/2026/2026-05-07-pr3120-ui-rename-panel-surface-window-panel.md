---
pr: 3120
title: "fix(ui) rename panel -> surface && window -> panel"
date: 2026-05-07
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/EntityModal/EntityModal.tsx"
  - "js/app/packages/app/component/EntityModal/MoveToProjectView.tsx"
  - "js/app/packages/app/component/FatalError.tsx"
  - "js/app/packages/app/component/HotkeyDebugger.tsx"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/PropertyFilterControl.tsx"
  - "js/app/packages/app/component/ResponsiveBlockToolbar.tsx"
  - "js/app/packages/app/component/SimpleDropdown.tsx"
  - "js/app/packages/app/component/TeamInviteAcceptance.tsx"
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/app-sidebar/invite-modal.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/auth/EmailForm.tsx"
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/auth/Shared.tsx"
  - "js/app/packages/app/component/auth/Signup.tsx"
  - "js/app/packages/app/component/auth/VerifyForm.tsx"
  - "js/app/packages/app/component/banner/Banner.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkDeleteView.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkEditEntityModal.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkMoveToProjectView.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkRenameEntitiesView.tsx"
  - "js/app/packages/app/component/command/CommandItem.tsx"
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/import-linear/ImportLinear.tsx"
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
  - "js/app/packages/app/component/interactive-onboarding/OnboardingEntityList.tsx"
  - "js/app/packages/app/component/interactive-onboarding/OnboardingProgress.tsx"
  - "js/app/packages/app/component/interactive-onboarding/components-lib.tsx"
  - "js/app/packages/app/component/interactive-onboarding/components/MockAppChrome.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/invite-team.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/review-pay.tsx"
  - "js/app/packages/app/component/ios-share-sheet/IosShareSheet.tsx"
  - "js/app/packages/app/component/macro-mcp-setup-modal/MacroMcpSetupModal.tsx"
  - "js/app/packages/app/component/mobile/MobileDock.tsx"
  - "js/app/packages/app/component/mobile/MobileDrawer.tsx"
  - "js/app/packages/app/component/mobile/MobileSearch.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/NewCallButton.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/SoupEntityActionDrawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search-operator-autocomplete.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-create-button.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/paywall/Paywall.tsx"
  - "js/app/packages/app/component/paywall/PaywallComponent.tsx"
  - "js/app/packages/app/component/property-edit-modal/PropertyEditorModal.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/component/settings/Appearance.tsx"
  - "js/app/packages/app/component/settings/Mcp.tsx"
  - "js/app/packages/app/component/settings/MobileApp.tsx"
  - "js/app/packages/app/component/settings/SettingsButton.tsx"
  - "js/app/packages/app/component/settings/Shortcuts.tsx"
  - "js/app/packages/app/component/settings/Team.tsx"
  - "js/app/packages/app/component/split-layout/SplitButtons.tsx"
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
  - "js/app/packages/app/component/split-layout/components/CollapsibleHeaderItem.tsx"
  - "js/app/packages/app/component/split-layout/components/PopoverSplitRenderer.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitContainer.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitFileMenu.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitLabel.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitToolbar.tsx"
  - "js/app/packages/app/component/split-layout/mobile/MobileSwipeBackContainer.tsx"
  - "js/app/packages/block-automation/component/Automation.tsx"
  - "js/app/packages/block-automation/component/AutomationComposer.tsx"
  - "js/app/packages/block-automation/component/AutomationTimePicker.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingBody.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingMediaColumn.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingMetaStrip.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingSectionShell.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingTranscriptColumn.tsx"
  - "js/app/packages/block-canvas/component/CanvasController.tsx"
  - "js/app/packages/block-canvas/component/CanvasRenderer.tsx"
  - "js/app/packages/block-canvas/component/FloatingMenu.tsx"
  - "js/app/packages/block-canvas/component/MediaSelector.tsx"
  - "js/app/packages/block-canvas/component/Swatch.tsx"
  - "js/app/packages/block-canvas/component/ToolBar.tsx"
  - "js/app/packages/block-channel/component/Compose.tsx"
  - "js/app/packages/block-chat/component/Chat.tsx"
  - "js/app/packages/block-code/component/TopBar.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/BottomReplyButtons.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
  - "js/app/packages/block-email/component/EmailPropertiesModal.tsx"
  - "js/app/packages/block-email/component/MessageActions.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
  - "js/app/packages/block-email/component/compose/ComposeBody.tsx"
  - "js/app/packages/block-email/component/compose/ComposeToolbar.tsx"
  - "js/app/packages/block-email/component/date-selector.tsx"
  - "js/app/packages/block-email/component/email-date-selector.tsx"
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/block-md/component/DiscussionInput.tsx"
  - "js/app/packages/block-md/component/DispatchAgentMenu.tsx"
  - "js/app/packages/block-md/component/FindAndReplace.tsx"
paths_total: 300
severity: user-facing
source: enriched
---

# fix(ui) rename panel -> surface && window -> panel

[#3120](https://github.com/macro-inc/macro/pull/3120), merged 2026-05-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Shared UI consumers use `Surface` for the former `Panel` and `Panel` for the former `Window`. The changes include `FatalError.tsx`, `TeamInviteAcceptance.tsx`, and the sidebar invite modal.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3077](https://github.com/macro-inc/macro/pull/3077): Consolidated the shared modal UI before this component rename.
