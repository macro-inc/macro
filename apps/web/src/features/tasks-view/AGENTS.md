# Tasks view

Main Tasks workspace and reusable task-list hosts. Projects and CRM embed `TasksViewProvider`;
only `TasksView` mounts saved-view sources, through the shared app GraphQL provider.

## Start here

- `tasks-view.tsx` + `tasks-view-context.tsx`: composition, filters, saved-view
  selection, and routing (`s0.tasks.savedView`).
- `queries/use-tasks-query.ts`: list, board, Gantt, and search ([query guide](queries/README.md)).
- `filters/task-saved-view.ts`: strict capture and permissive decoding over `features/saved-views/`.
- `core/task-due-date.ts`: date buckets and midnight or time zone restarts.

## Boundaries

- Embedded Project and CRM task lists get no saved-view management; single-project hosts
  drop the Project facet and repeated columns via `hideTaskProject` / `hideTaskAssignees`.
- `SubtaskHostContext`: a host's `onCreateTask` scopes Add subtask; without one, none.
- `views`, `projects`, and `time` (`enable-time-tracking`) are separate sidebar
  sections with independent route restoration keys.
- Filter Assignee uses `features/soup/assignee-picker.tsx`: roster and agents,
  selected outsiders kept and one `Me` row; preserve stored fixed-self identities.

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
- Mark row opens via `features/notifications/mark-row-seen.ts`. Close menus before mobile action dialogs (`onCloseAutoFocus`).
- Tree: branch on `state.layout`, not the flag; `source.items()` is pre-nested.
- Columns (`enable-task-columns`): only `useTasksView().columns` reads it. `flag()` swaps layout, Sort and Group
  for `TasksViewMenu`: no Tree tab; Show subtasks stores `layout: 'tree'` under List. Columns: not on phones, read on
  open. No layout: rows as before. A layout is table mode: `TaskList` holds widths in root CSS variables, no `u-list`.
  `state.columns`: the device's layout; a saved view has its own. Ids: `core/task-columns.ts`; cells: `task-column-cells.tsx`.

## Checks

From `apps/web`:
- `bun run test src/features/tasks-view`
- `just test-functional task-tree.spec.ts task-columns.spec.ts` (Tree, Board status change, Display menu, column resize, move)
