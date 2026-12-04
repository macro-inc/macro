---
pr: 9245
title: "fix(tasks): refine list layout and property controls"
date: 2026-11-02
area: "tasks"
crates:
  - "web"
paths:
  - ".agents/rules/web/architecture.md"
  - ".agents/rules/web/solid.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/PreviewPanel.test.tsx"
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "apps/web/src/components/app/split-layout/README.md"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitToolbar.tsx"
  - "apps/web/src/components/app/split-layout/context.ts"
  - "apps/web/src/components/app/split-layout/layoutUtils.ts"
  - "apps/web/src/components/app/split-layout/tests/SplitToolbar.test.tsx"
  - "apps/web/src/components/icon/square-task-cancelled-circle.svg"
  - "apps/web/src/components/icon/square-task-created-circle.svg"
  - "apps/web/src/components/icon/square-task-done-circle.svg"
  - "apps/web/src/components/icon/square-task-in-progress-circle.svg"
  - "apps/web/src/components/icon/square-task-in-review-circle.svg"
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/icon/system/fill/priority-urgent-fill.svg"
  - "apps/web/src/components/icon/system/fill/task-canceled-fill.svg"
  - "apps/web/src/components/icon/system/fill/task-completed-fill.svg"
  - "apps/web/src/components/icon/system/fill/x-circle-fill.svg"
  - "apps/web/src/components/icon/system/regular/cube-dashed.svg"
  - "apps/web/src/components/icon/system/regular/priority-urgent.svg"
  - "apps/web/src/components/icon/system/regular/task-cancelled.svg"
  - "apps/web/src/components/icon/system/regular/task-created.svg"
  - "apps/web/src/components/icon/system/regular/task-done.svg"
  - "apps/web/src/components/icon/system/regular/task-in-progress.svg"
  - "apps/web/src/components/icon/system/regular/task-in-review.svg"
  - "apps/web/src/components/icon/system/regular/user-circle-dashed.svg"
  - "apps/web/src/components/icon/wide-priority-none.svg"
  - "apps/web/src/components/icon/wide-readme.md"
  - "apps/web/src/components/list/ListViewport.tsx"
  - "apps/web/src/components/list/README.md"
  - "apps/web/src/components/list/StickyVirtualizer.tsx"
  - "apps/web/src/components/list/create-list-controller.test.ts"
  - "apps/web/src/components/list/create-list-controller.ts"
  - "apps/web/src/components/list/sticky-header.ts"
  - "apps/web/src/components/priority-collapse/PriorityCollapseOverflowSensor.tsx"
  - "apps/web/src/components/priority-collapse/README.md"
  - "apps/web/src/components/priority-collapse/createPriorityCollapser.test.ts"
  - "apps/web/src/components/priority-collapse/createPriorityCollapser.ts"
  - "apps/web/src/components/ui/components/Checkbox.docs.tsx"
  - "apps/web/src/components/ui/components/Checkbox.tsx"
  - "apps/web/src/components/ui/components/HoverCard.tsx"
  - "apps/web/src/components/ui/components/ProgressPill.docs.tsx"
  - "apps/web/src/components/ui/components/ProgressPill.test.ts"
  - "apps/web/src/components/ui/components/ProgressPill.tsx"
  - "apps/web/src/components/ui/index.ts"
  - "apps/web/src/components/view-shell/README.md"
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/components/view-shell/create-sidebar-motion.ts"
  - "apps/web/src/features/block-canvas/block-embed-adapter.tsx"
  - "apps/web/src/features/block-md/component/InlinePropertyValue.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/tests/channel-detail-top-bar.test.tsx"
  - "apps/web/src/features/command/CommandItem.tsx"
  - "apps/web/src/features/entity/README.md"
  - "apps/web/src/features/entity/components/MultiSelectCheckbox.tsx"
  - "apps/web/src/features/entity/components/ProjectBreadCrumb.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-layout.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-single-line-layout.tsx"
  - "apps/web/src/features/entity/composed/list-entity/shared.tsx"
  - "apps/web/src/features/entity/extractors-property/entity-key-properties.test.tsx"
  - "apps/web/src/features/entity/extractors-property/entity-key-properties.tsx"
  - "apps/web/src/features/entity/extractors-property/property-helpers.ts"
  - "apps/web/src/features/entity/extractors-property/task-property-control.tsx"
  - "apps/web/src/features/entity/owner/owner-display.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/tasks/TaskListHeader.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/tasks/list-property-value.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/tasks/task-grid-layout.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/tasks/task-grid-template.ts"
  - "apps/web/src/features/next-soup/soup-view/views/tasks/task-group-header.tsx"
  - "apps/web/src/features/projects/components/project-chip.tsx"
  - "apps/web/src/features/projects/components/project-row.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/projects.test.tsx"
  - "apps/web/src/features/projects/queries/project-model.ts"
  - "apps/web/src/features/projects/queries/project-soup.test.ts"
  - "apps/web/src/features/projects/queries/project-soup.ts"
  - "apps/web/src/features/projects/views/project-assignment.tsx"
  - "apps/web/src/features/projects/views/project-picker.tsx"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/component/ListPropertyValue.test.tsx"
  - "apps/web/src/features/property/component/ListPropertyValue.tsx"
  - "apps/web/src/features/property/component/ProjectLinkPill.tsx"
  - "apps/web/src/features/property/component/PropertyValuePill.tsx"
  - "apps/web/src/features/property/component/propertyValue/PropertyTooltip.tsx"
  - "apps/web/src/features/property/component/propertyValue/PropertyValueIcon.tsx"
  - "apps/web/src/features/property/core/Root.test.tsx"
  - "apps/web/src/features/property/debug/PropertyDebug.tsx"
  - "apps/web/src/features/property/editors/inline/InlineEditor.tsx"
  - "apps/web/src/features/property/editors/inline/InlineLinkEditor.tsx"
  - "apps/web/src/features/property/editors/inline/InlineNumberEditor.tsx"
  - "apps/web/src/features/property/editors/inline/InlineTextEditor.tsx"
paths_total: 142
severity: user-facing
source: backfilled
---

# fix(tasks): refine list layout and property controls

[#9245](https://github.com/macro-inc/macro/pull/9245), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Task rows and property values were difficult to distinguish in compact layouts, with duplicated controls and excess space around icon-only columns. Project task-completion counts were not available to the list presentation. Long grouped lists lost their context while scrolling, and rapid selection invalidated unrelated rows.

## Fix

- Edit status and priority through leading task icons, preserving property editors, optimistic updates, and rollback.
- Refine desktop column order, creator avatars, group-header alignment, and narrow-pane spacing with content-sized Updated columns and persistent desktop headers.
- Animate automatic sidebar collapse at narrow widths while preserving the saved open preference.
- Keep task and project group headers pinned within their scroller, preserving collapse controls, mobile chrome clearance, and keyboard visibility; synchronize geometry after pagination to prevent blank lists.
- Use keyed row selection and focus subscriptions and disable list-checkbox motion for rapid selection.
- Configure grid columns with typed arrays and default Project before Assignees; use explicit mutually exclusive rendering branches.
- Compact phone rows while preserving unread indicators, selection, and property touch targets; keep tag pills compact.
- Show up to three tag chips, preserve a lone named tag, and collapse more chips and folder labels on measured overflow while preserving navigation and title space.
- Use ghost property controls, dim empty values, and show folder and assigned project values beneath their hover-card headings.
- Show property-specific empty copy and icons in the properties panel, with touch sizing scoped to the relevant controls.
- Add reusable borderless progress pills and rings, and show permission-aware project completion summaries with empty and completed states.
- Unify task and empty-property icons and add configurable status and urgent-priority theme colors.
- Remove unused priority/status SVG variants and the sticky-header test files.
- Update task layout, property, icon, theme, list, and frontend convention guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/PreviewPanel.test.tsx`
- `apps/web/src/components/app/split-layout/tests/SplitToolbar.test.tsx`
- `apps/web/src/components/list/create-list-controller.test.ts`
- `apps/web/src/components/priority-collapse/createPriorityCollapser.test.ts`
- `apps/web/src/components/ui/components/ProgressPill.test.ts`
- `apps/web/src/components/view-shell/ViewShell.test.tsx`
- `apps/web/src/features/channel/Channel/tests/channel-detail-top-bar.test.tsx`
- `apps/web/src/features/entity/extractors-property/entity-key-properties.test.tsx`
- `apps/web/src/features/projects/projects.test.tsx`
- `apps/web/src/features/projects/queries/project-soup.test.ts`
- `apps/web/src/features/property/component/ListPropertyValue.test.tsx`
- `apps/web/src/features/property/core/Root.test.tsx`

## Prior art

_not recorded_
