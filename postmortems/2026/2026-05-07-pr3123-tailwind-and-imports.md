---
pr: 3123
title: "fix(ui): tailwind and imports"
date: 2026-05-07
area: "ui"
crates: []
paths:
  - "js/app/biome.jsonc"
  - "js/app/package.json"
  - "js/app/packages/app/component/BundleUpdateProgressBar.tsx"
  - "js/app/packages/app/component/ChatWithAgentButton.tsx"
  - "js/app/packages/app/component/DevStatusBar.tsx"
  - "js/app/packages/app/component/EmailAuth.tsx"
  - "js/app/packages/app/component/EntityModal/EntityModal.tsx"
  - "js/app/packages/app/component/EntityModal/MoveToProjectView.tsx"
  - "js/app/packages/app/component/EntityModal/RenameView.tsx"
  - "js/app/packages/app/component/EntitySelectionToolbarModal.tsx"
  - "js/app/packages/app/component/FatalError.tsx"
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/HotkeyDebugger.tsx"
  - "js/app/packages/app/component/ItemDragAndDrop.tsx"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/PreviewPanel.tsx"
  - "js/app/packages/app/component/PropertyDisplayControl.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterAction.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterProperty.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterPropertyPill.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueBoolean.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueEntity.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueSelect.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueSelectMulti.tsx"
  - "js/app/packages/app/component/PropertyFilterControl.tsx"
  - "js/app/packages/app/component/ResponsiveBlockToolbar.tsx"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/SimpleDropdown.tsx"
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/app/component/TeamInviteAcceptance.tsx"
  - "js/app/packages/app/component/analytics-context.tsx"
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/app-sidebar/invite-modal.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
  - "js/app/packages/app/component/auth/EmailForm.tsx"
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/auth/LoginOptions.tsx"
  - "js/app/packages/app/component/auth/Shared.tsx"
  - "js/app/packages/app/component/auth/Signup.tsx"
  - "js/app/packages/app/component/auth/VerifyForm.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkDeleteView.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkEditEntityModal.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkMoveToProjectView.tsx"
  - "js/app/packages/app/component/bulk-edit-entity/BulkRenameEntitiesView.tsx"
  - "js/app/packages/app/component/command/CommandItem.tsx"
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/command/category-search-filters.ts"
  - "js/app/packages/app/component/command/index.ts"
  - "js/app/packages/app/component/command/state.ts"
  - "js/app/packages/app/component/command/useCommandItems.ts"
  - "js/app/packages/app/component/global-share-modal/GlobalShareModal.tsx"
  - "js/app/packages/app/component/import-linear/ImportLinear.tsx"
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
  - "js/app/packages/app/component/interactive-onboarding/MobileWebSignupSent.tsx"
  - "js/app/packages/app/component/interactive-onboarding/MobileWebWelcome.tsx"
  - "js/app/packages/app/component/interactive-onboarding/OnboardingEntityList.tsx"
  - "js/app/packages/app/component/interactive-onboarding/OnboardingProgress.tsx"
  - "js/app/packages/app/component/interactive-onboarding/components-lib.tsx"
  - "js/app/packages/app/component/interactive-onboarding/components/MockAppChrome.tsx"
  - "js/app/packages/app/component/interactive-onboarding/create-onboarding-state.test.ts"
  - "js/app/packages/app/component/interactive-onboarding/lessons/about-us.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/choose-plan.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/command-k.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/composers-preview.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/create-entity.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/home.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/index.ts"
  - "js/app/packages/app/component/interactive-onboarding/lessons/invite-team.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/launch.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/markdown-mentions.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/review-pay.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/sidebar-nav.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/team-choice.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/welcome.tsx"
  - "js/app/packages/app/component/interactive-onboarding/onboarding-context.tsx"
  - "js/app/packages/app/component/interactive-onboarding/sandbox/sandbox-store.ts"
  - "js/app/packages/app/component/interactive-onboarding/use-list-navigation.ts"
  - "js/app/packages/app/component/interactive-onboarding/use-onboarding-checkout.ts"
  - "js/app/packages/app/component/ios-share-sheet/IosShareSheet.tsx"
  - "js/app/packages/app/component/macro-mcp-setup-modal/MacroMcpSetupModal.tsx"
  - "js/app/packages/app/component/mobile/EntityRow.tsx"
  - "js/app/packages/app/component/mobile/MobileDock.tsx"
  - "js/app/packages/app/component/mobile/MobileDrawer.tsx"
  - "js/app/packages/app/component/mobile/MobileSearch.tsx"
  - "js/app/packages/app/component/mobile/mobileSearchState.ts"
  - "js/app/packages/app/component/next-soup/actions/index.ts"
  - "js/app/packages/app/component/next-soup/actions/make-block-sender-action.ts"
  - "js/app/packages/app/component/next-soup/actions/make-copy-action.ts"
  - "js/app/packages/app/component/next-soup/actions/make-copy-branch-name-action.ts"
  - "js/app/packages/app/component/next-soup/actions/make-copy-link-action.ts"
  - "js/app/packages/app/component/next-soup/actions/make-delete-action.ts"
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
  - "js/app/packages/app/component/next-soup/actions/make-move-to-project-action.ts"
  - "js/app/packages/app/component/next-soup/actions/make-rename-action.ts"
  - "js/app/packages/app/component/next-soup/actions/make-share-action.ts"
  - "js/app/packages/app/component/next-soup/actions/use-block-entity-commands.ts"
  - "js/app/packages/app/component/next-soup/actions/use-entity-action-hotkeys.ts"
  - "js/app/packages/app/component/next-soup/create-soup-state.test.ts"
paths_total: 838
severity: user-facing
source: enriched
---

# fix(ui): tailwind and imports

[#3123](https://github.com/macro-inc/macro/pull/3123), merged 2026-05-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`js/app/biome.jsonc` enables import organization. The patch reorders imports and simplifies Tailwind utilities across the app, including using `inset-px` for the split modal in `EntityModal.tsx`.

## How it was found

_not recorded_

## Prevention

`js/app/biome.jsonc` enables the import organizer. No new regression test added.

## Prior art

- [#2851](https://github.com/macro-inc/macro/pull/2851): Earlier update to Tailwind utility syntax.
