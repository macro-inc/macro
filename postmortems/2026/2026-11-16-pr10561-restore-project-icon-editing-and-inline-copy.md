---
pr: 10561
title: "fix(menus): restore project icon editing and inline copy feedback"
date: 2026-11-16
area: "menus"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - ".agents/rules/web/ui.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitHeaderContextMenu.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/components/app/split-layout/context.ts"
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/ui/components/CopyButton.docs.tsx"
  - "apps/web/src/components/ui/components/CopyButton.test.tsx"
  - "apps/web/src/components/ui/components/CopyButton.tsx"
  - "apps/web/src/components/ui/components/CopyMenuItem.test.tsx"
  - "apps/web/src/components/ui/components/Dropdown.docs.tsx"
  - "apps/web/src/components/ui/components/Dropdown.test.tsx"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/components/ui/index.ts"
  - "apps/web/src/components/ui/utils/create-copy-state.ts"
  - "apps/web/src/features/block-database/component/TopBar.tsx"
  - "apps/web/src/features/block-database/component/WebhooksDialog.tsx"
  - "apps/web/src/features/block-database/views/database-page-actions.test.tsx"
  - "apps/web/src/features/block-database/views/database-page-actions.tsx"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/block-email/views/email-thread-parts.tsx"
  - "apps/web/src/features/block-form/components/share/audience-panel.tsx"
  - "apps/web/src/features/block-form/form-link-sharing.tsx"
  - "apps/web/src/features/block-md/component/DispatchAgentMenu.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskGithubPullRequests.tsx"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/block-md/component/useMarkdownDocumentDownload.ts"
  - "apps/web/src/features/block-md/component/useMarkdownDocumentTools.tsx"
  - "apps/web/src/features/block-pr/primitives/pr-file-operations.ts"
  - "apps/web/src/features/block-pr/views/PrDetail.tsx"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetDraftMenu.tsx"
  - "apps/web/src/features/calendar-view/copy-event-mention.ts"
  - "apps/web/src/features/channel/Channel/ChannelTitleMenu.tsx"
  - "apps/web/src/features/channel/Channel/create-channel-message-actions.ts"
  - "apps/web/src/features/channel/Message/ActionMenu.tsx"
  - "apps/web/src/features/channel/Mobile/ActionDrawer.tsx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/crm-action-items.ts"
  - "apps/web/src/features/crm/navigation-adapter.ts"
  - "apps/web/src/features/crm/views/copy-link-button.tsx"
  - "apps/web/src/features/crm/views/saved-views-menu.tsx"
  - "apps/web/src/features/drive-view/components/DriveBreadcrumbs.tsx"
  - "apps/web/src/features/drive-view/drive-folder-actions.tsx"
  - "apps/web/src/features/email-thread/components/copy-subject-button.tsx"
  - "apps/web/src/features/entity-appearance/AGENTS.md"
  - "apps/web/src/features/entity-appearance/appearance-dialog.tsx"
  - "apps/web/src/features/entity-appearance/appearance-menu.tsx"
  - "apps/web/src/features/entity-appearance/components/appearance-picker.test.ts"
  - "apps/web/src/features/entity-appearance/views/appearance-editor.tsx"
  - "apps/web/src/features/entity-appearance/views/appearance-menu.tsx"
  - "apps/web/src/features/entity-appearance/views/mobile/appearance-menu.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-row.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-stacks.tsx"
  - "apps/web/src/features/favorites/FavoriteContextMenu.tsx"
  - "apps/web/src/features/meetings/components/meeting-copy-button.tsx"
  - "apps/web/src/features/next-soup/actions/make-copy-branch-name-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-copy-branch-name-action.ts"
  - "apps/web/src/features/next-soup/actions/make-copy-entity-id-action.ts"
  - "apps/web/src/features/next-soup/actions/make-copy-link-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-copy-link-action.ts"
  - "apps/web/src/features/next-soup/actions/make-github-link-action.ts"
  - "apps/web/src/features/notifications/components/NotificationMuteMenu.tsx"
  - "apps/web/src/features/projects/components/project-row-menu.test.tsx"
  - "apps/web/src/features/projects/components/project-row-menu.tsx"
  - "apps/web/src/features/projects/core/project.ts"
  - "apps/web/src/features/projects/project-breadcrumb.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/projects.test.tsx"
  - "apps/web/src/features/projects/projects.tsx"
  - "apps/web/src/features/projects/queries/project-identity.ts"
  - "apps/web/src/features/projects/views/projects-collection.test.tsx"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/property/tags/EntityTagSubmenu.test.tsx"
  - "apps/web/src/features/property/tags/EntityTagSubmenu.tsx"
  - "apps/web/src/features/property/tags/TagPicker.tsx"
  - "apps/web/src/features/property/tags/index.ts"
  - "apps/web/src/features/property/tags/tag-picker-session.ts"
  - "apps/web/src/features/reviews-view/components/ReviewContextMenu.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsSidebar.tsx"
  - "apps/web/src/features/routines/components/routine-run-button.tsx"
  - "apps/web/src/features/routines/routine-detail.test.tsx"
  - "apps/web/src/features/routines/routine-detail.tsx"
  - "apps/web/src/features/routines/views/routine-detail.tsx"
  - "apps/web/src/features/saved-views/components/saved-view-menu.tsx"
  - "apps/web/src/features/scheduling/views/owner-settings-section.tsx"
  - "apps/web/src/features/settings/MobileApp.tsx"
  - "apps/web/src/features/soup/SoupEntityActionDrawer.tsx"
  - "apps/web/src/features/soup/SoupEntityActionsDropdown.tsx"
  - "apps/web/src/features/soup/SoupEntityActionsMenu.test.tsx"
  - "apps/web/src/features/soup/SoupEntityActionsMenu.tsx"
  - "apps/web/src/features/soup/SoupEntityContextMenu.tsx"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "apps/web/src/features/system-status/views/SystemStatusDashboard.tsx"
  - "apps/web/src/features/tasks-view/views/task-saved-views.tsx"
  - "apps/web/src/lib/core/comments/discussion/Discussion.tsx"
  - "apps/web/src/lib/core/component/ContextMenu.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
paths_total: 118
severity: user-facing
source: backfilled
---

# fix(menus): restore project icon editing and inline copy feedback

[#10561](https://github.com/macro-inc/macro/pull/10561), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Task-project header icons navigated instead of opening appearance editing.
Action menus used inconsistent icons and dismissed after copying, moving
confirmation away from the action. Appearance and tag actions also handed
off to separate popovers rather than keeping their menu context.

## Fix

- Separate editable project-header icons from breadcrumb navigation while
  preserving read-only and flag-disabled navigation.
- Use the same action glyphs across header, context, preview, and mobile
  menus; document canonical icons and keep mute-duration choices text-only.
- Share debounced copy state across buttons, dropdowns, context menus, and
  mobile action sheets. Transition explicit icons to a plain green check
  without success toasts or duplicate icons.
- Embed the existing appearance and tag pickers in desktop submenus; keep
  header appearance popovers and mobile sheets.
- Use a picker-shaped skeleton while the icon submenu loads instead of the
  branded logo loader.
- Keep tag checkbox toggles open for multiple selections, while desktop row
  picks save and close. Add Back navigation through tag creation without
  losing the draft or keyboard selection.
- Preserve picker state during optimistic updates, keyboard navigation,
  failed-write handling, and tag editing after parent-menu dismissal.
- Remove the redundant document Add icon pill while retaining header and
  menu editing.
- Update interaction guidance and regression coverage.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/ui/components/CopyButton.test.tsx`
- `apps/web/src/components/ui/components/CopyMenuItem.test.tsx`
- `apps/web/src/components/ui/components/Dropdown.test.tsx`
- `apps/web/src/features/block-database/views/database-page-actions.test.tsx`
- `apps/web/src/features/entity-appearance/components/appearance-picker.test.ts`
- `apps/web/src/features/next-soup/actions/make-copy-branch-name-action.test.ts`
- `apps/web/src/features/next-soup/actions/make-copy-link-action.test.ts`
- `apps/web/src/features/projects/components/project-row-menu.test.tsx`
- `apps/web/src/features/projects/projects.test.tsx`
- `apps/web/src/features/projects/views/projects-collection.test.tsx`
- `apps/web/src/features/property/tags/EntityTagSubmenu.test.tsx`
- `apps/web/src/features/routines/routine-detail.test.tsx`
- `apps/web/src/features/soup/SoupEntityActionsMenu.test.tsx`

## Prior art

_not recorded_
