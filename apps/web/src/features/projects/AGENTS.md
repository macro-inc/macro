# Projects

Task projects (`initiative`/`INITIATIVE`, `TOKENS.create.initiative`; `project`
is legacy Drive folders): collections, saved views, detail pages (Overview,
Tasks, Files, Time), and creation from task pickers in the Tasks workspace.

## Start here

- `projects.tsx`: authorized source composition.
- `core/project.ts` + `core/project-saved-view.ts`: identity, scopes, and the
  saved-view codec.
- `views/projects-collection.tsx`: collection state, list and Gantt rows.
- `project-detail.tsx` + `project-title-menu.tsx`: the detail host.
- `project-entity-detail.tsx`: the detail as `EntityDetail` shows it (Home's
  project route), with its side panel; the host keeps the section and actions.
- `project-property-creation.ts`: inline create from a task's Project picker.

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
  (`deleteRecords`, <=1 s), and holds the shown view (`createShownProjectDeleteHold`)
  until `leaveDeletedProject` clears Back/Forward (closing its split beside others
  when nothing came before it); title menu captures callbacks first (`primitives/delete-shown-project.ts`).
- Rename and delete use owner-bound imperative dialogs; recheck edit rights.
- Under `enable-project-folders`, `projectSections` adds `files` (`project-files-tab.tsx`
  via `ensureInitiativeFolder`), phones render `project-files-section.tsx`, and
  Drive placement uses `project-location-picker.tsx`.

## Checks

From `apps/web`:

- `bun run test src/features/projects src/features/tasks-view src/features/saved-views src/components/app/mobile`

Docs: `docs/agent-guide/tasks.md`, `docs/guides/project-templates.md`.
