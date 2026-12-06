---
pr: 14374
title: "fix(crm): reuse open split for CRM lists and pipelines"
date: 2026-12-06
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/context/pipelines.ts"
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/core/navigation.test.ts"
  - "apps/web/src/features/crm/core/navigation.ts"
  - "apps/web/src/features/crm/crm-hosted-content.ts"
  - "apps/web/src/features/crm/navigation-adapter.test.ts"
  - "apps/web/src/features/crm/navigation-adapter.ts"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/route-views.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/pipeline.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "apps/web/src/features/database/browser-test/grid.tsx"
  - "apps/web/src/features/database/browser-test/keyboard-range.browser.e2e.ts"
  - "apps/web/src/features/database/components/grid-cell.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/features/database/core/database-view.test.ts"
  - "apps/web/src/features/database/core/database-view.ts"
  - "apps/web/src/features/database/primitives/cell-selection.test.ts"
  - "apps/web/src/features/database/primitives/cell-selection.ts"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): reuse open split for CRM lists and pipelines

[#14374](https://github.com/macro-inc/macro/pull/14374), merged 2026-12-06.

## Symptom

When a CRM contact or company was already open in one split and a Customers list (People, Companies, or a pipeline) was open in another split, clicking or Shift-clicking that record's row opened a duplicate copy in the list's split instead of focusing the split already showing it. Shift-clicking a People or Companies row from a single pane also replaced the list inline instead of opening a new split.

## Root cause

Three CRM-local gaps kept list and pipeline opens from matching the shared split-reuse contract:

1. `CrmWorkspaceView`'s `openRecord` ignored the click/keyboard event from `SoupViewList` instead of declining modified opens (`shiftKey`, `metaKey`, `ctrlKey`, `altKey`, or non-primary button), so Shift-clicks never reached `openEntityInSplitFromUnifiedList`.
2. `createCrmRoute`'s `showRecord` defaulted `allowDuplicate: true` (requiring an explicit `followLink: true` only passed by a contact's company pill), did not activate the source pane before navigating, did not return keyboard focus when the router yielded to an existing split, and carried the source split's `crm` tab search parameter onto the yielded split.
3. Pipeline title cells (`GridCell` -> `DatabaseRecordsView` -> `PipelineDatabaseEditor` -> `openPipelineRecord`) dropped the click/keyboard event, `DatabaseTable`'s capture-phase `createCellSelection` swallowed Shift-clicks once a cell anchor existed, and `createAppCrmNavigation`'s `openWithSplit` did not check `paneShowing` or avoid `redirectLegacyRoutes` injecting `crm.tab=people` onto a yielded contact split.

## Fix

- Add `isModifiedOpenEvent` and `createCrmRecordOpeners` in `apps/web/src/features/crm/core/navigation.ts` so People and Companies rows decline modified opens (handing Shift-clicks to `openEntityInSplitFromUnifiedList`) and pipeline rows route Shift-clicks/Shift+Enter on desktop through `openWithSplit`.
- Update `createCrmRoute` in `apps/web/src/features/crm/route-adapter.ts` (and `route-views.tsx`) so user-initiated `open` always disallows duplicates, activates the source pane before navigating, strips the source `crm` tab search parameter when yielding to another holder, and returns keyboard focus to the activated split on desktop. Remove the obsolete `followLink` option.
- Forward the optional click/keyboard event from `GridCell` through `DatabaseRecordsView` and pipeline adapters, opt `onOpenTitleMention` title cells into bypassing `createCellSelection`'s Shift-click range selection (`data-cell-shift-open`, leaving non-CRM databases untouched), and update `openCrmRecordWithSplit` (`navigation-adapter.ts`) to check `paneShowing` and yield via `crmRecordYieldContent` with `{ preferNewSplit: false, focusShownPane: true, allowDuplicate: false, search: {} }` when another desktop split already shows the record.

## How it was found

Observed while testing CRM People, Companies, and pipelines across split panes on dev.

## Prevention

Added regression tests in `apps/web/src/features/crm/route-adapter.test.tsx`, `apps/web/src/features/crm/core/navigation.test.ts`, `apps/web/src/features/crm/navigation-adapter.test.ts`, `apps/web/src/features/database/core/database-view.test.ts`, `apps/web/src/features/database/components/grid-cell.test.tsx`, `apps/web/src/features/database/primitives/cell-selection.test.ts`, and `apps/web/src/features/database/browser-test/keyboard-range.browser.e2e.ts` covering plain clicks, Enter, Shift-clicks (including after prior table clicks), Shift+Enter, non-CRM database preservation, focus return, activation ordering, and search-parameter preservation.

## Prior art

- `postmortems/2026/2026-11-24-pr11991-focus-a-split-already-showing-a-shift-click-target.md` (#11991) — Shift-click focusing a split already showing the target instead of duplicating.
- `postmortems/2026/2026-11-24-pr11989-bring-up-the-split-already-showing-a-clicked-file.md` (#11989) — activating the source pane before navigating so router activation of the already-open split wins.
- `postmortems/2026/2026-12-01-pr12908-reuse-a-result-s-open-split-instead-of-opening-it.md` (#12908) — reusing an already-open split for list/search activation.
- `postmortems/2026/2026-12-02-pr13076-focus-the-split-a-click-or-enter-finds-already.md` (#13076) — returning keyboard focus when explicit click/Enter reuses an open split.
- PR #11979 (`44e71d5b88e`) — added `followLink` to `route-adapter.ts` for the contact company pill while leaving list opens with `allowDuplicate: true`.
- PR #8344 (`317d6ae3f7f`) — originally set `allowDuplicate: true` in `route-adapter.ts`.
