# drive-view

## What it is

The Drive workspace (`/app/drive`) for browsing, organizing, searching,
previewing, sharing, and recovering files, documents, databases, forms, and
folders. The redesigned workspace is gated behind `enableDriveRedesign`
(`enable-drive-redesign`), preserving the legacy workspace when off.

## Start here

- `drive-view.tsx`: composition root, `DriveProvider`, and flag switch between
  `DriveRedesignEntry` and legacy `DriveWorkspace`.
- `drive-redesign-entry.tsx`: single FE-70 device switch (`isTouchDevice()`) to
  `views/redesign/drive-redesign-workspace.tsx` or
  `views/mobile/drive-redesign-mobile.tsx`.
- `core/`: pure models for ordering, filters (`drive-filters.ts`), optimistic
  folders, Trash summaries, share provenance, and state-machine definitions.
- `primitives/`: view preferences, inline edit (`drive-inline-edit.ts`), undo,
  Ask AI, folder search, browse state, and `createDriveActiveSelection`.
- `drive-redesign-host.ts`: traced write handlers (`driveOperation`) for Move,
  Trash, Duplicate, Undo, and Ask AI.
- `queries/`: per-folder contents, paginated Trash, and batched share provenance.
- `views/shared/use-drive-display-items.ts`: desktop/touch shared display model.

## Scope & boundaries

- Owns: Drive browsing UI, folder hierarchy, List/Grid modes, inline
  rename/create, undoable moves/trash, Starred, Shared with me, and Trash.
- Not here: GraphQL Soup transport (`src/lib/queries/soup/`), on-device cache
  (`src/lib/graphql-cache/`), Projects (`src/features/projects/`).

## Gotchas

- **State machines & Solid scopes:** Model modes with lifecycles (writes in
  flight, timers) via `@macro-inc/machine` in `core/` + `createSolidMachine`,
  never interdependent booleans. Keep typed input text outside machine states
  (state transitions remount their scope). Keep selection in the view via
  `registerSelection`, never copied into context.
- **Trash & cache effects:** `trashEntity` updates Soup lists via cache effects
  (FE-58); Trash only needs to refetch the folder tree and Trash list.
- **Shared with me keying:** The redesign's **All** tab runs one Soup query per
  share source (`sharedSections`; search stays one feed). Key section loops by
  bucket (`sharedBuckets`), never by group objects, or paging remounts sections.
- **Context menu & tooltip CSS:** `SoupEntityContextMenu` defaults to `h-full` —
  pass `as="div" class="h-auto"` on stacked list rows and `class="grid min-w-0"`
  on grid cards. `<Tooltip>` renders `inline-flex` (`min-width: auto`); wrap
  truncated filenames in `min-w-0 max-w-full` or `min-w-0 flex-1`.
- **FE-70 mobile boundary:** Files in `views/mobile/` must obey
  `tsx-mobile-view-closed` (no `isTouchDevice`, no `touch:`/`not-touch:`
  modifiers; put shared helpers in `views/shared/` or `components/`).
- **Browser fixture providers:** `SoupEntityActionsMenu` requires
  `GlobalAppStateProvider` and `MutationUndoProvider` (stubbed in fixture).

## Checks

From `apps/web`:

- `bun run test --maxWorkers=2 src/features/drive-view/`
- `bunx playwright test --config src/features/drive-view/browser-test/playwright.config.ts`
- `just check` (from repo root)

## Related

- `.agents/rules/web/mobile.md` · `.agents/rules/web/design-system.md` ·
  `docs/agent-guide/files.md`
