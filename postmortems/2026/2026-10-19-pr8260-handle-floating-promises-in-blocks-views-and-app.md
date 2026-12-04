---
pr: 8260
title: "fix(web): handle floating promises in blocks, views and app components"
date: 2026-10-19
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/GlobalHotkeys.tsx"
  - "apps/web/src/components/app/sidebar-next/list-nav.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts"
  - "apps/web/src/features/block-agent/context/create-queue-controller.ts"
  - "apps/web/src/features/block-ai/queries/create-ai.ts"
  - "apps/web/src/features/block-canvas/component/TopBar.tsx"
  - "apps/web/src/features/block-chat/component/Chat.tsx"
  - "apps/web/src/features/block-code/component/TopBar.tsx"
  - "apps/web/src/features/block-database/browser-test/document.browser.e2e.ts"
  - "apps/web/src/features/block-database/views/database-page-actions.tsx"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/block-fig/queries/create-fig.ts"
  - "apps/web/src/features/block-fig/views/fig-viewer.tsx"
  - "apps/web/src/features/block-image/component/TopBar.tsx"
  - "apps/web/src/features/block-md/component/ComposeSkill.tsx"
  - "apps/web/src/features/block-md/component/ComposeTask.tsx"
  - "apps/web/src/features/block-md/component/DispatchAgentMenu.tsx"
  - "apps/web/src/features/block-md/component/FindAndReplace.tsx"
  - "apps/web/src/features/block-md/component/InstructionsEditor.tsx"
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "apps/web/src/features/block-md/component/MediaSelector.tsx"
  - "apps/web/src/features/block-md/component/useMarkdownDocumentDownload.ts"
  - "apps/web/src/features/block-md/component/useTaskBranchNameHotkey.ts"
  - "apps/web/src/features/block-md/queries/create-document-with-tags.ts"
  - "apps/web/src/features/block-pdf/PdfViewer/InternalPDFViewer.ts"
  - "apps/web/src/features/block-pdf/PdfViewer/index.ts"
  - "apps/web/src/features/block-pdf/component/DefinitionLookup/index.tsx"
  - "apps/web/src/features/block-pdf/component/Document.tsx"
  - "apps/web/src/features/block-pdf/component/PageNumberInput.tsx"
  - "apps/web/src/features/block-pdf/component/PageOverlay.tsx"
  - "apps/web/src/features/block-pdf/component/Placeable.tsx"
  - "apps/web/src/features/block-pdf/signal/search.ts"
  - "apps/web/src/features/block-pdf/signal/tab.ts"
  - "apps/web/src/features/block-pdf/store/comments/commentEffect.ts"
  - "apps/web/src/features/block-pdf/store/comments/commentOperations.ts"
  - "apps/web/src/features/block-project/component/Block.tsx"
  - "apps/web/src/features/block-project/component/ProjectCreateMenu.tsx"
  - "apps/web/src/features/block-psd/queries/create-psd.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.test.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-range-move.test.ts"
  - "apps/web/src/features/block-spreadsheet/queries/create-spreadsheet.ts"
  - "apps/web/src/features/block-unknown/component/Block.tsx"
  - "apps/web/src/features/block-unknown/component/TopBar.tsx"
  - "apps/web/src/features/calendar-view/calendar-target-request.ts"
  - "apps/web/src/features/calendar-view/calendar-view.tsx"
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/drive-view/drive-detail-navigation.tsx"
  - "apps/web/src/features/drive-view/primitives/drive-route-state.ts"
  - "apps/web/src/features/drive-view/queries/folder-creation.ts"
  - "apps/web/src/features/drive-view/views/CanvasDetail.tsx"
  - "apps/web/src/features/drive-view/views/CodeDetail.tsx"
  - "apps/web/src/features/drive-view/views/ImageDetail.tsx"
  - "apps/web/src/features/drive-view/views/UnknownDetail.tsx"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/editor-adapter.ts"
  - "apps/web/src/features/email-compose/primitives/attachment-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/src/features/email-compose/undo-send.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-message/attachment-action-adapter.ts"
  - "apps/web/src/features/email-thread/thread-action-adapter.tsx"
  - "apps/web/src/features/email-thread/thread-completion-adapter.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/home/home-calendar-preview.ts"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/integrations/import-linear/ImportLinear.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/property/editors/inline/InlineLinkEditor.tsx"
  - "apps/web/src/features/property/editors/inline/InlineNumberEditor.tsx"
  - "apps/web/src/features/property/editors/inline/InlineTextEditor.tsx"
  - "apps/web/src/features/property/editors/popover/DateEditor.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyOptionSelector.tsx"
  - "apps/web/src/features/property/tags/TagPicker.tsx"
  - "apps/web/src/features/reviews-view/reviews-view.tsx"
  - "apps/web/src/features/scheduling/calendar-actions.tsx"
  - "apps/web/src/features/settings/Appearance.tsx"
  - "apps/web/src/features/settings/Settings.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "apps/web/src/features/tasks-view/route-views.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "apps/web/src/features/tasks-view/tasks-view.tsx"
  - "apps/web/src/features/theme/utils/themeUtils.ts"
severity: user-facing
source: enriched
---

# fix(web): handle floating promises in blocks, views and app components

[#8260](https://github.com/macro-inc/macro/pull/8260), merged 2026-10-19.

## Symptom

Web block, view and app code left rejected promises unhandled, including failures during logout, refetch and clipboard writes.

## Root cause

Call sites in these features started promise-returning work without awaiting it or handling its rejection.

## Fix

Await operations that determine completion and use existing error reporting for asynchronous failures. Use explicit `void` for nonrejecting or self-handling calls. In `themeUtils.ts`, report clipboard success only after the write completes.

## How it was found

_not recorded_

## Prevention

Update affected navigation and mutation tests to await completion without changing their assertions.

## Prior art

- [#8259](https://github.com/macro-inc/macro/pull/8259): Prior batch of the same floating-promise cleanup.
- [#8258](https://github.com/macro-inc/macro/pull/8258): Earlier batch of the same cleanup.
- [#8257](https://github.com/macro-inc/macro/pull/8257): Established the promise-handling approach used by this batch.
