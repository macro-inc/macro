# Tasks view

Main Tasks workspace and reusable task-list hosts. Projects and CRM embed
`TasksViewProvider`; only `TasksView` mounts saved-view sources, through the
shared app GraphQL provider.

## Start here

- `tasks-view.tsx` + `tasks-view-context.tsx`: composition, filters, saved-view
  selection, and routing (`s0.tasks.savedView`).
- `queries/use-tasks-query.ts`: the list, board, Gantt, and search query.
- `filters/task-saved-view.ts`: strict capture and permissive decoding over
  `features/saved-views/`.
- `core/task-due-date.ts`: date buckets and midnight or time zone restarts.

## Boundaries

- Embedded Project and CRM task lists get no saved-view management;
  single-project hosts drop the Project facet and repeated columns via
  `hideTaskProject` / `hideTaskAssignees`.
- `views`, `projects`, and `time` (`enable-time-tracking`) are separate sidebar
  sections with independent route restoration keys.
- Filter Assignee uses `features/soup/assignee-picker.tsx`: roster and agents,
  selected outsiders kept, `Me` as `@viewer`, and `Unassigned`.

## Gotchas

- While text search keeps service order (`sortsSearchResults: false`), never
  mutate the stored sort. Local `sortTasks` matches the server's `name` order
  (`compareSoupNames`) so revalidation doesn't move rows.
- Project groups use cached initiative labels, No Project last. Priority groups
  are always Urgent, High, Medium, Low, Unset, whatever the sort direction.
- Never persist temporary saved-view filters in entry snapshots; clear
  `savedView` in built-in tab navigation before applying tab filters.
- Reject update completions older than the draft or selected revision, and
  block ordinary saves while unsupported settings remain.
- Scope task-only column widths with `.task-grid-row.task-grid-icon-creator`
  so stylesheet load order can't override them.
- The AI filter planner rejects the whole plan on unknown or ambiguous people,
  and fences completions by account, navigation, and filter edits.
- Mark row opens via `features/notifications/mark-row-seen.ts`. Close menus
  before opening mobile action dialogs (`onCloseAutoFocus`).
- Pass the list-owned status-category snapshot into row due-date rendering so
  completed and canceled categories suppress overdue warnings without per-row reads.
- Keep pull-request link inputs cached independently of status categories; reproject
  closed-state ordering and priority on catalog changes without refetching links.

## Checks

From `apps/web`:

- `bun run test src/features/tasks-view`
- `bunx playwright test --config src/lib/core/internal/browser-test/playwright.config.ts task-filters.browser.e2e.ts`
- `bunx playwright test --config src/features/tasks-view/browser-test/playwright.config.ts project-grouping.browser.e2e.ts`
