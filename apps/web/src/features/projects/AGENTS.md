# Projects

Task projects (`initiative`/`INITIATIVE`, `TOKENS.create.initiative`; `project`
is legacy Drive folders): collections, saved views, detail pages (Overview,
Tasks, Time), and creation from task pickers. They live in the Tasks workspace.

## Start here

- `projects.tsx`: authorized source composition.
- `core/project.ts` + `core/project-saved-view.ts`: identity, scopes, and the
  saved-view codec.
- `views/projects-collection.tsx`: collection state, list and Gantt rows.
- `project-detail.tsx` + `project-title-menu.tsx`: the detail host.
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
- The page's own delete (`commands.delete`) resolves when the server answers:
  it leaves at once with no toast while the refresh runs on.
- Before resolving it drops the record from the GraphQL cache (`deleteRecords`,
  at most 1 s, skipped while paused), so the Projects list never shows it from
  a cached page (`project.delete.cache_drop` span).
- The page holds the project it showed (`createShownProjectDeleteHold`) until
  `leaveDeletedProject`, never flashing a skeleton or "Project unavailable"; a
  refused delete releases at once.
- The title menu captures the id and callbacks first: the delete can dispose it
  (`primitives/delete-shown-project.ts`). `leaveDeletedProject` clears it from
  Back/Forward, and closes its split beside others when nothing came before it.
- Rename and delete use owner-bound imperative dialogs; recheck edit rights.
- Under `enable-project-folders`, `projectSections` adds `files` (`views/project-files-tab.tsx`,
  lazily provisioning via `ensureInitiativeFolder`), phones render `views/mobile/project-files-section.tsx`,
  and Drive placement uses `components/project-location-picker.tsx`.

## Checks

From `apps/web`:

- `bun run test src/features/projects src/features/tasks-view src/features/saved-views src/components/app/mobile`

Docs: `docs/agent-guide/tasks.md`, `docs/guides/project-templates.md`.
