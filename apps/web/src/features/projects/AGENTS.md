# Projects

Task projects (`initiative`/`INITIATIVE`, `TOKENS.create.initiative`; `project`
is legacy Drive folders): collections, saved views, detail pages (Overview,
Tasks, Files, Time), and creation from task pickers in the Tasks workspace.
Inline create from a task's Project picker: `project-property-creation.ts`.

## Gotchas

- A project view mounts one full read (`createProjectSource`); labels use the
  light identity read. Refresh only via `refreshProjectQueries(ids)`, never
  timers or focus refetches.
- Open projects through `openProject` so a project split retargets in place;
  the legacy `initiative-view` route beside an open project stalls loading.
- Phones falling back from Gantt to List keep the raw saved layout; entry
  snapshots exclude temporary edits.
- Pick the task empty state from unfiltered task IDs before layout queries, so
  filtered-empty stays distinct from empty.
- Template creation goes through the application ledger. Failed assignment
  picks stay selected; stale completions are rejected.
- `commands.delete` resolves on server reply, drops the cache record
  (`deleteRecords`), and holds the shown view (`createShownProjectDeleteHold`)
  until `leaveDeletedProject` clears Back/Forward (closing its split beside
  others when nothing came before it). The title menu captures callbacks first
  (`primitives/delete-shown-project.ts`).
- Rename and delete use owner-bound imperative dialogs; recheck edit rights.
- `enable-project-folders` adds the `files` section (`projectSections`,
  `ensureInitiativeFolder`) and Drive placement
  (`components/project-location-picker.tsx`).

## Checks

From `apps/web`:

- `bun run test src/features/projects src/features/tasks-view src/features/saved-views src/components/app/mobile`

Docs: `docs/agent-guide/tasks.md`, `docs/guides/project-templates.md`.
