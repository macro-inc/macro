---
pr: 1316
title: "fix(statuses): restore status menu icons and unify menu and board scrolling"
date: 2026-12-12
area: "statuses"
crates:
  - "apps/web"
paths:
  - ".agents/rules/web/ui.md"
  - "apps/web/src/components/app/side-panel/SidePanel.tsx"
  - "apps/web/src/components/gantt/gantt-chart.tsx"
  - "apps/web/src/components/icon/system/IconSystemGallery.tsx"
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/icon/system/fill/task-duplicate-fill.svg"
  - "apps/web/src/components/kanban/kanban-board.tsx"
  - "apps/web/src/components/ui/components/Panel.tsx"
  - "apps/web/src/components/ui/components/Scroll.tsx"
  - "apps/web/src/components/ui/index.ts"
  - "apps/web/src/features/block-md/component/ComposeSkill.tsx"
  - "apps/web/src/features/block-md/component/MarkdownDocument.tsx"
  - "apps/web/src/features/block-md/history/HistoryWorkspace.tsx"
  - "apps/web/src/features/block-pr/views/PrDetail.tsx"
  - "apps/web/src/features/channel/Participants/ParticipantsList.tsx"
  - "apps/web/src/features/channels-view/components/ChannelThreadsView.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailSection.tsx"
  - "apps/web/src/features/document-composer/components/document-fields.tsx"
  - "apps/web/src/features/drive-view/views/drive-sidebar.tsx"
  - "apps/web/src/features/email-compose/views/compose-body.tsx"
  - "apps/web/src/features/projects/components/project-description-composer.tsx"
  - "apps/web/src/features/property/component/propertyValue/PropertyValueIcon.test.tsx"
  - "apps/web/src/features/property/component/propertyValue/PropertyValueIcon.tsx"
  - "apps/web/src/features/property/editors/popover/EditorPopover.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyOptionSelector.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyOptionSelector.tsx"
  - "apps/web/src/features/suggestions/components/suggestion-dialog.tsx"
  - "apps/web/src/features/task-composer/views/shared/task-composer-parts.tsx"
  - "apps/web/src/features/ui-gallery/UiGallery.tsx"
  - "apps/web/src/features/ui-gallery/components/GallerySidebar.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/core/component/CustomScrollbar.test.tsx"
  - "apps/web/src/lib/core/component/CustomScrollbar.tsx"
  - "apps/web/src/lib/core/component/ScrollArea.tsx"
  - "apps/web/src/lib/core/component/TaskStatusIcon.test.tsx"
  - "apps/web/src/lib/core/component/TaskStatusIcon.tsx"
severity: user-facing
source: written
---

# fix(statuses): restore status menu icons and unify menu and board scrolling

[#1316](https://github.com/macro-inc/macro-internal/pull/1316).

## Symptom

Built-in statuses showed no icon in the status picker and wherever else
`PropertyValueIcon` draws them. Priority icons still showed.

## Root cause

[#975](https://github.com/macro-inc/macro-internal/pull/975) let
`PropertyValueIcon` draw a Status only when its option id was not in a set of
known ids. That set held every fixed id in `PROPERTY_OPTION_IDS`, the built-in
Status ids included, so each built-in status was ruled out as a Status.

## Fix

Only Priority's fixed ids rule out a Status icon. The same PR moves option
menus and every `@ui` `Scroll` user onto `ScrollArea` and adds `scroll-fade-y`;
none of that is part of this cause.

## How it was found

A user report that status menu options had lost their icons, then reading the
history of `PropertyValueIcon`.

## Prevention

`PropertyValueIcon.test.tsx` renders every built-in Status, a catalog copy and
a custom Status, and fails on the old condition. No test rendered this
component's Status icons before.

## Prior art

- [#6537](https://github.com/macro-inc/macro/pull/6537) restored the custom status glyphs in the same component, which had imported generic ones; a different cause.
- [#6611](https://github.com/macro-inc/macro/pull/6611) did the same for priority glyphs.
