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
source: backfilled
---

# fix(web): handle floating promises in blocks, views and app components

[#8260](https://github.com/macro-inc/macro/pull/8260), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

`apps/web` has 593 `typescript/no-floating-promises` violations, and each dropped rejection becomes an unhandled rejection. We're fixing them rather than suppressing them, then enforcing the rule. This PR is 4 of 4, after #8257, #8258 and #8259; the lint-enabling PR merges last.

This PR fixes 149 violations in the `block-*` features, the view features (email, calendar, tasks, channels and others), `settings`, `theme`, and the app shell components (84 files). The two violations in `block-pdf/signal/location.ts` are fixed by #8208, so this PR leaves that file alone.

## Fix

The decision order matches #8257:

1. `await` or `return` it.
2. Otherwise, a single `.catch` reporting through `Telemetry.error` or an existing toast.
3. `void` only when the promise can't reject.

About half of the `void`s are split-router `navigate` calls. The runner settles every navigation through a resolve-only deferred, so they don't reject. The rest are self-handling calls, each with a reason.

Counts in this PR: `await` 14 (7 in tests), `return` 0, `.catch` 32, `void` 90, restructured 13.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/sidebar-next/list-nav.test.tsx`
- `apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts`
- `apps/web/src/features/block-database/browser-test/document.browser.e2e.ts`
- `apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.test.ts`
- `apps/web/src/features/block-spreadsheet/primitives/create-range-move.test.ts`
- `apps/web/src/features/email-compose/primitives/attachment-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/send-schedule.test.ts`

## Prior art

_not recorded_
