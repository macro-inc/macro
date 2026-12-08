# drive-view

The Drive workspace (`/app/drive`): browse, organize, search, preview, share,
and recover items. The redesign is gated by `enable-drive-redesign`; the legacy
workspace stays when it is off. Not here: Soup transport (`lib/queries/soup`),
the on-device cache (`lib/graphql-cache`), Projects (`features/projects`).

## Start here

- `drive-view.tsx`: composition root and the redesign/legacy switch;
  `drive-redesign-entry.tsx`: the one `isTouchDevice()` switch.
- `drive-redesign-host.ts`: traced writes (`driveOperation`) for Move, Trash,
  Duplicate, Undo, and Ask AI.
- `views/shared/use-drive-display-items.ts`: the shared display model.

## Gotchas

- Keep selection in the view (`registerSelection`,
  `createDriveActiveSelection`), never in context.
- `trashEntity` updates Soup lists through cache effects: Trash refetches only
  the folder tree and the Trash list.
- Shared with me's All tab runs one Soup query per share source: key section
  loops by bucket (`sharedBuckets`), never group objects, or paging remounts.
- `SoupEntityContextMenu` defaults to `h-full`: pass `as="div" class="h-auto"`
  on stacked rows and `class="grid min-w-0"` on grid cards. `<Tooltip>` is
  `inline-flex`; wrap truncated names in `min-w-0 max-w-full` or `min-w-0
  flex-1`.
- Desktop filters are one filter-bar button per group, never one Filter menu;
  each menu reuses `FilterOptionList` or `SearchableMultiSelectInline`. Don't
  hand-build menus in `drive-filter-bar.tsx`.
- Under `enable-project-folders`, project-backed folders (`initiativeId != null`)
  use initiative appearance/Share, inline `Files|Tasks|Overview`, and exclude
  tasks in folder queries (`filterBackingFolders` hides them when off).

## Checks

From `apps/web`:

- `bun run test --maxWorkers=2 src/features/drive-view/`

## Related

- [Files walkthrough](../../../../../docs/agent-guide/files.md)
