---
pr: 12916
title: "fix(web): close menus on copy and check standalone copy buttons in place"
date: 2026-12-03
area: "web"
crates:
  - "web"
paths:
  - ".agents/rules/web/ui.md"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/ui/components/CopyButton.test.tsx"
  - "apps/web/src/components/ui/components/CopyMenuItem.test.tsx"
  - "apps/web/src/components/ui/components/Dropdown.docs.tsx"
  - "apps/web/src/components/ui/components/Dropdown.test.tsx"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/components/ui/index.ts"
  - "apps/web/src/components/ui/utils/announce-copied.test.ts"
  - "apps/web/src/components/ui/utils/announce-copied.ts"
  - "apps/web/src/components/ui/utils/create-copy-state.ts"
  - "apps/web/src/features/block-canvas/README.md"
  - "apps/web/src/features/block-canvas/views/canvas-context-menu.tsx"
  - "apps/web/src/features/block-canvas/views/mobile/canvas-sheets.tsx"
  - "apps/web/src/features/block-canvas/views/shared/canvas-header-parts.tsx"
  - "apps/web/src/features/block-canvas/views/shared/canvas-inspector-parts.tsx"
  - "apps/web/src/features/block-canvas/views/shared/canvas-view-parts.tsx"
  - "apps/web/src/features/block-fig/components/copy-icon-button.tsx"
  - "apps/web/src/features/block-fig/components/design-panel.tsx"
  - "apps/web/src/features/block-fig/components/dev-inspect.tsx"
  - "apps/web/src/features/block-fig/primitives/create-fig-review.ts"
  - "apps/web/src/features/block-fig/views/fig-viewer.tsx"
  - "apps/web/src/features/block-fig/views/present-mode.tsx"
  - "apps/web/src/features/block-form/form-block.tsx"
  - "apps/web/src/features/block-form/form-global-sharing.test.tsx"
  - "apps/web/src/features/block-form/form-global-sharing.tsx"
  - "apps/web/src/features/block-form/form-link-sharing.tsx"
  - "apps/web/src/features/block-form/views/shared/form-block-header-parts.tsx"
  - "apps/web/src/features/block-md/component/DispatchAgentMenu.tsx"
  - "apps/web/src/features/block-md/component/useMarkdownDocumentDownload.ts"
  - "apps/web/src/features/block-md/component/useMarkdownDocumentTools.tsx"
  - "apps/web/src/features/block-pdf/component/PageOverlay.tsx"
  - "apps/web/src/features/block-pptx/components/stage-context-menu.tsx"
  - "apps/web/src/features/block-pr/hooks/usePrShare.tsx"
  - "apps/web/src/features/block-pr/primitives/pr-file-operations.ts"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar-view/copy-event-mention.ts"
  - "apps/web/src/features/calendar-view/copy-guest-emails.ts"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/changes/components/CopyFilePathButton.tsx"
  - "apps/web/src/features/changes/primitives/create-changes.ts"
  - "apps/web/src/features/channel/Call/ActiveCallLink.tsx"
  - "apps/web/src/features/channel/Channel/create-channel-message-actions.ts"
  - "apps/web/src/features/channel/Message/ActionMenu.tsx"
  - "apps/web/src/features/channel/Mobile/ActionDrawer.tsx"
  - "apps/web/src/features/channel/Participants/ChannelBotRow.tsx"
  - "apps/web/src/features/channel/Participants/ChannelBotsPanel.tsx"
  - "apps/web/src/features/crm/browser-test/member-access/workspace-adapters.tsx"
  - "apps/web/src/features/crm/browser-test/pipelines.tsx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/context/pipelines.ts"
  - "apps/web/src/features/crm/navigation-adapter.ts"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/views/pipeline.tsx"
  - "apps/web/src/features/crm/views/saved-views-menu.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-copy-link.test.ts"
  - "apps/web/src/features/entity/extractors-notification/notification-copy-link.ts"
  - "apps/web/src/features/entity/extractors-notification/notification-row.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-stacks.tsx"
  - "apps/web/src/features/entity/extractors/entity-email-participants.tsx"
  - "apps/web/src/features/gtm-invite/InviteLinksPortal.tsx"
  - "apps/web/src/features/inbox/AdminConsentRequiredDialog.tsx"
  - "apps/web/src/features/meetings/components/meeting-copy-button.tsx"
  - "apps/web/src/features/meetings/components/meeting-list.tsx"
  - "apps/web/src/features/meetings/manage-meetings-dialog.tsx"
  - "apps/web/src/features/onboarding/components/controls.tsx"
  - "apps/web/src/features/onboarding/components/team-panels.tsx"
  - "apps/web/src/features/onboarding/context/onboarding-context.tsx"
  - "apps/web/src/features/onboarding/create-app-onboarding-context.ts"
  - "apps/web/src/features/onboarding/primitives/team-step.ts"
  - "apps/web/src/features/onboarding/views/team-step.tsx"
  - "apps/web/src/features/routines/routine-row-menu-actions.ts"
  - "apps/web/src/features/routines/routine-template.tsx"
  - "apps/web/src/features/routines/views/share-template-dialog.tsx"
  - "apps/web/src/features/saved-views/components/saved-view-list.tsx"
  - "apps/web/src/features/saved-views/components/saved-view-menu.tsx"
  - "apps/web/src/features/scheduling/booking-link.ts"
  - "apps/web/src/features/scheduling/components/event-review.tsx"
  - "apps/web/src/features/scheduling/context/scheduling-context.tsx"
  - "apps/web/src/features/scheduling/scheduling.tsx"
  - "apps/web/src/features/scheduling/views/owner-settings-section.tsx"
  - "apps/web/src/features/settings/Appearance.tsx"
  - "apps/web/src/features/settings/TeamGeneral.tsx"
  - "apps/web/src/features/settings/TeamInviteLinkSection.tsx"
  - "apps/web/src/features/soup/SoupEntityActionDrawer.tsx"
  - "apps/web/src/features/theme/components/ThemeEdit3.tsx"
  - "apps/web/src/features/theme/utils/themeUtils.ts"
  - "apps/web/src/features/ui-gallery/toast-inventory.tsx"
  - "apps/web/src/lib/core/comments/discussion/Discussion.tsx"
  - "apps/web/src/lib/core/component/ContextMenu.tsx"
  - "apps/web/src/lib/core/component/ImageActions/ImageActionButtons.tsx"
  - "apps/web/src/lib/core/component/ImageActions/createImageActions.test.ts"
  - "apps/web/src/lib/core/component/ImageActions/createImageActions.ts"
  - "apps/web/src/lib/core/component/ImageGalleryPreview.tsx"
  - "apps/web/src/lib/core/component/ImagePreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
paths_total: 119
severity: user-facing
source: enriched
---

# fix(web): close menus on copy and check standalone copy buttons in place

[#12916](https://github.com/macro-inc/macro/pull/12916), merged 2026-12-03.

## Symptom

Copy actions showed inconsistent success toasts, including on controls that already showed a checkmark.

## Root cause

Copy actions used the same success feedback regardless of whether they lived in a menu or remained visible after the copy.

## Fix

Menu copy items copy and dismiss the menu. Standalone controls use `CopyFeedback`, while keyboard and command-menu actions use a common toast.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/ui/components/CopyButton.test.tsx`, `CopyMenuItem.test.tsx`, and `utils/announce-copied.test.ts` cover the feedback paths.

## Prior art

None found.
