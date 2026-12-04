# Projects

## What it is

Task projects (initiatives, not legacy Drive folders): project collections,
saved project views, project detail pages (Overview, Tasks, Time), and project
creation from task pickers.

## Start here

- `projects.tsx`: authorized source composition and `CrmRecordProjectsList`.
- `core/project.ts` + `core/project-saved-view.ts`: identity, viewer-relative
  scopes, and `projects` saved-view codec.
- `project-saved-views.tsx` + `views/project-saved-views.tsx`: saved-view
  wiring and dialogs (over `features/saved-views/`).
- `views/projects-collection.tsx` + `views/projects-list.tsx` +
  `views/project-row-menus.tsx`: collection state, list/Gantt rows, and menus.
- `project-detail.tsx` + `project-title-menu.tsx`: desktop/mobile detail host.
- `add-project-tasks.tsx` + `primitives/add-project-tasks.ts`: assigning
  existing tasks with retry/lifetime guards.
- `project-property-creation.ts` + `create-project-dialog.tsx`: inline create
  from a task's Project picker (`EntityEditor`).
- `../project-templates/`: gated project template picker/editor (see its
  `AGENTS.md`).

## Scope & boundaries

- Projects live inside the Tasks workspace (no separate mobile dock item);
  reuses `features/saved-views/`, `features/tasks-view/`, `components/discussion/`,
  and `features/time-tracking/project-time.tsx` (gated on `enable-time-tracking`).
- Use `initiative` / `INITIATIVE` and `TOKENS.create.initiative` for projects;
  `project` / `PROJECT` and `TOKENS.create.project` are legacy Drive folders.

## Gotchas

- **Single source & identity reads:** A project view mounts one full read
  (`createProjectSource`); breadcrumbs/labels use the lightweight identity read
  (never load task counts just to edit appearance). Refresh only via
  `registerProjectRevalidation` / `refreshProjectQueries(ids)` — no timers or
  focus refetches.
- **Split reuse & routing:** Open projects through `openProject`
  (`open-project.ts`) so existing project splits retarget in place; opening the
  legacy `initiative-view` route beside an open project stalls on loading.
  Determine visible sections via `projectSections` / `shownProjectSection`.
- **Saved views & layouts:** Preserve raw saved layout when phones fall back
  from Gantt to List; exclude temporary edits from entry snapshots. Reject
  unknown nested settings and reset pending creation on account changes. Use
  `useBeforeLeave` to confirm leaving dirty new drafts.
- **Empty states & clicks:** Pick the task empty state from unfiltered project
  task IDs before layout queries (so filtered-empty stays distinct from truly
  empty). Capture read-only property-cell clicks as project navigation before
  inert triggers swallow them.
- **Templates & assignments:** Route template creation through the application
  ledger, not ordinary initiative creation. Keep failed task-assignment picks
  selected for retry and reject stale completions on project/picker change.
- **Title menu & dialogs:** Open rename/delete via owner-bound imperative
  dialogs and recheck edit permissions before writes.

## Checks

From `apps/web`:

- `bun run test src/features/projects src/features/tasks-view src/features/saved-views src/components/app/mobile`
- `bunx playwright test --config src/lib/core/internal/browser-test/playwright.config.ts task-filters.browser.e2e.ts`
- `bunx playwright test --config src/features/projects/browser-test/create-from-picker/playwright.config.ts`
- `bunx playwright test --config src/features/projects/browser-test/tasks-header/playwright.config.ts`
- `bun run type-check`

## Related

- `docs/agent-guide/tasks.md` · `docs/design/saved-views.md` ·
  `docs/guides/project-templates.md`
