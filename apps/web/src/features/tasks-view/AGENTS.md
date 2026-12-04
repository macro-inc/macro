# Tasks view

## What it is

Main Tasks workspace and reusable task-list hosts. Projects and CRM embed
`TasksViewProvider`; only `TasksView` mounts saved-view sources (using the
shared app GraphQL provider, never a feature-local one).

## Start here

- `tasks-view.tsx` + `tasks-view-context.tsx`: list/detail composition, filters,
  saved-view selection, and router integration (`s0.tasks.savedView`).
- `queries/use-tasks-query.ts`: shared list, board, Gantt, and search query.
- `filters/task-saved-view.ts` + `primitives/create-task-saved-view-draft.ts`:
  strict capture, permissive decoding with skipped-condition diagnostics, and
  revision-aware draft reconciliation over `features/saved-views/`.
- `components/TasksDetailView.tsx`: desktop (`views/task-detail-pane.tsx`) vs
  mobile (`views/mobile/task-detail-pane.tsx`) detail switch.
- `views/task-saved-views.tsx`: sidebar/mobile saved-view lists and action
  dialogs.
- `core/task-due-date.ts`: view-owned date-bucket boundaries and midnight/tz
  query restarts.

## Scope & boundaries

- Keep embedded Project/CRM task consumers free of saved-view management and
  single-project hosts free of the Project filter facet; hosts drop repeated
  columns via `hideTaskProject` / `hideTaskAssignees` (`TaskList` derives rows
  and headers from them).
- Keep `views` (tasks + saved task views), `projects` (projects + saved project
  views), and `time` (`enable-time-tracking`, `useTasksTimeView`) as separate
  sidebar sections with independent Tasks/Projects route restoration keys.
- Use `features/soup/assignee-picker.tsx` for shared filter Assignee selection
  (team roster + agents only, preserving selected outsiders, semantic `Me` /
  `@viewer`, and `Unassigned`); `Created by` uses lazy contact sources.

## Gotchas

- **Sorting & search:** While text search keeps search-service order
  (`sortsSearchResults: false`), never mutate stored sort. Local `sortTasks`
  must match server `name` order (`compareSoupNames`, ICU root order, unnamed
  last, newest update then descending ID) so revalidation does not jump rows.
- **Grouping:** Project groups use server/cache-supplied initiative labels
  (resolving via identity query only while labeled by key) with No Project last;
  Priority groups always order Urgent → High → Medium → Low → Unset regardless
  of item sort direction.
- **Saved-view drafts & revisions:** Never persist temporary saved-view filters
  in entry snapshots; clear `savedView` in built-in tab navigation before
  applying tab filters so drafts never become dirty. Preserve raw saved layout
  across mobile/flag fallbacks. Reject update completions older than draft or
  selected-detail revision, and block ordinary saves while unsupported settings
  remain until explicit banner cleanup.
- **CSS & layout:** Scope task-only column widths with
  `.task-grid-row.task-grid-icon-creator` so stylesheet load order cannot
  override them. Register row collapse items with `src/components/priority-collapse/`.
- **AI filter planner:** Resolve complete per-label person evidence without a
  prompt catalog; reject the entire plan on unknown/ambiguous people, and fence
  completions by account/session, navigation, and filter edits.
- **Read markers & dialogs:** Mark row opens through
  `features/notifications/mark-row-seen.ts`. Close menus/drawers before opening
  mobile action dialogs (`onCloseAutoFocus`) and fence deletions by account.

## Checks

From `apps/web`:

- `bun run test src/features/tasks-view`
- `bun run type-check`
- `bunx playwright test --config src/lib/core/internal/browser-test/playwright.config.ts task-filters.browser.e2e.ts`
- `bunx playwright test --config src/features/tasks-view/browser-test/playwright.config.ts project-grouping.browser.e2e.ts`

## Related

- `docs/agent-guide/tasks.md` · `docs/design/saved-views.md`
