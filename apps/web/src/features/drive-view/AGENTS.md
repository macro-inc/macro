# drive-view

The Drive workspace (`/app/drive`): browse, organize, search, preview, share,
and recover items. The redesign is gated by `enable-drive-redesign`; the legacy
workspace stays when it is off. Not here: Soup transport (`lib/queries/soup`),
the on-device cache (`lib/graphql-cache`), Projects (`features/projects`).

## Start here

- `drive-view.tsx`: composition root and the redesign/legacy switch;
  `drive-redesign-entry.tsx`: the one `isTouchDevice()` switch.
- `core/`: pure models (ordering, `drive-filters.ts`, optimistic folders,
  Trash, share provenance, machine definitions); `primitives/`: preferences,
  inline edit, undo, Ask AI, browse state, `createDriveActiveSelection`.
- `drive-redesign-host.ts`: traced writes (`driveOperation`) for Move, Trash,
  Duplicate, Undo, and Ask AI.
- `views/shared/use-drive-display-items.ts`: the shared display model.

## Gotchas

- Model modes with lifecycles (writes in flight, timers) as `@macro-inc/machine`
  machines, never interdependent booleans. Keep typed text outside machine
  states; keep selection in the view (`registerSelection`), never in context.
- `trashEntity` updates Soup lists through cache effects: Trash refetches only
  the folder tree and the Trash list.
- Shared with me's All tab runs one Soup query per share source: key section
  loops by bucket (`sharedBuckets`), never group objects, or paging remounts.
- `SoupEntityContextMenu` defaults to `h-full`: pass `as="div" class="h-auto"`
  on stacked rows and `class="grid min-w-0"` on grid cards. `<Tooltip>` is
  `inline-flex`; wrap truncated names in `min-w-0 max-w-full` or `min-w-0
  flex-1`.
- `ViewShell.Content` is a block box: give it `class="flex flex-col"` when its
  children are `min-h-0 flex-1` scrollers, or they grow, never scroll, and the
  frame clips them.
- The browser fixture stubs `GlobalAppStateProvider` and `MutationUndoProvider`,
  which `SoupEntityActionsMenu` needs.
- Under `enable-project-folders`, project-backed folders (`initiativeId != null`)
  show the initiative icon/appearance, inline `Files | Tasks | Overview`
  (`drive-project-inline-view.tsx`), canonical initiative Share, and exclude
  tasks (`subType: 'TASK'`) in folder queries; when off,
  `filterBackingFolders`/`hideProjectBackingFolders` preserve legacy behavior.

## Checks

From `apps/web`:

- `bun run test --maxWorkers=2 src/features/drive-view/`
- `bunx playwright test --config src/features/drive-view/browser-test/playwright.config.ts`
  (the `phone-webkit` project needs `bunx playwright install webkit` or
  `PLAYWRIGHT_WEBKIT_EXECUTABLE_PATH`; `--project chromium` skips it)

Docs: `docs/agent-guide/files.md`.
