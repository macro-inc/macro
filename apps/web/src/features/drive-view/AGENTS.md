# drive-view

## What it is

The Drive workspace (`/app/drive`) for browsing, organizing, searching,
previewing, sharing, and recovering files, documents, databases, forms, and
folders. The redesigned desktop and touch workspace is gated behind the
`enableDriveRedesign` (`enable-drive-redesign`) feature flag while keeping the
legacy workspace intact when the flag is off.

## Start here

- `drive-view.tsx`: composition root, shared `DriveProvider`, and feature-flag
  switch into `DriveRedesignEntry` vs legacy `DriveWorkspace`.
- `drive-redesign-entry.tsx`: single FE-70 device switch (`isTouchDevice()`)
  between `views/redesign/drive-redesign-workspace.tsx` (desktop) and
  `views/mobile/drive-redesign-mobile.tsx` (touch).
- `core/`: pure models for folder/file ordering, Browse vs All files filtering,
  time buckets, extension-preserving rename ranges, breadcrumb collapsing, undo
  entries, Trash hierarchy summaries, filter presets and the folder
  eligibility rule the list and provenance reads share (`drive-filters.ts`),
  optimistic folder state (`drive-optimistic-folders.ts`), and Shared with me
  provenance partitioning (`drive-share-provenance.ts`).
- `primitives/`: reactive view preferences, inline edit coordination
  (`drive-inline-edit.ts`, running the machine in `core/drive-inline-edit.ts`), undo
  manager, optimistic folder controller (`drive-optimistic-folders.ts`), Ask AI
  pending state (`drive-ask-ai.ts`), the sidebar folder filter
  (`drive-folder-search.ts`), list and grid focus, selection and expansion
  (`drive-browse-state.ts`, kept per Drive state so it starts over without an
  effect), the active-selection registry the redesign context reads through
  (`createDriveActiveSelection`), and agent teammate lookup
  (`use-drive-agents.ts`).
- `drive-redesign-host.ts`: the redesign's writes. Move, Trash, Duplicate,
  Undo (keyboard and toast), and Ask AI each run as one `drive.*`
  interaction trace (`driveOperation`) that also times the reads after the
  write. Trash reads only the folder tree and Trash again: `trashEntity`
  already updated the Soup lists from the write's cache effects (FE-58).
- `views/redesign/drive-filter-bar.tsx`,
  `components/redesign/share-provenance-badge.tsx`, and
  `views/mobile/drive-redesign-mobile-filter-strip.tsx`: second-row Ask AI +
  filters (desktop: a button per filter group whose menu is Soup's
  `FilterOptionList` for Type, Modified and Source and
  `SearchableMultiSelectInline` for People and Tags; touch: Type / People /
  Modified / Source sheets), Shared with me scope switcher
  (`All` / `Shared directly` / `Team & Channels`), and provenance badges for
  desktop and touch.
- `queries/`: Drive data sources, per-folder live contents adapter
  (`drive-folder-contents.ts`), paginated Trash adapter (`drive-trash.ts`), and
  batched viewer-relative share provenance lookup
  (`drive-share-provenance.ts`).
- `views/shared/use-drive-display-items.ts`: unified display model shared by
  desktop and touch views without crossing the FE-70 boundary.

## Scope

- Owns: Drive browsing UI, folder hierarchy presentation, view modes
  (List/Grid), inline rename/create, undoable moves/trash, Starred &
  Trash tabs.
- Not here: GraphQL Soup list transport (`apps/web/src/lib/queries/soup/`),
  on-device GraphQL cache (`apps/web/src/lib/graphql-cache/`), Projects
  workspace (`apps/web/src/features/projects/`).

## Checks

- Unit tests: `bun run test --maxWorkers=2 src/features/drive-view/` (from `apps/web`)
- Backend-free browser suite:
  `bunx playwright test --config src/features/drive-view/browser-test/playwright.config.ts`
  (from `apps/web`). The fixture draws a stand-in sidebar; `?sidebar` mounts
  the real one (`DriveRedesignSidebarContent`). `?many` adds thirty root
  folders, documents, shared documents, trashed files and favorites, so My
  Drive, Recent, Shared with me, Starred, Trash and the sidebar outgrow a
  phone screen. `drive-mobile-scroll.browser.e2e.ts` scrolls each touch view
  at 390x844 in Chromium and in WebKit (`phone-webkit`:
  `bunx playwright install webkit`, or `PLAYWRIGHT_WEBKIT_EXECUTABLE_PATH`);
  `--project chromium` skips WebKit. `pdf-detail-frame.html` puts the PDF
  view's frame in a phone pane under a floating header.
- Static & code rules: `just check`

## Gotchas

- Model a redesign view's modes as one union, not booleans and nullables that
  an effect keeps consistent. A mode with a lifecycle (a write in flight,
  timers, late answers to drop) is a `@macro-inc/machine` definition in
  `core/` with `step`/`simulate` tests, run by `createSolidMachine` (the inline
  edit, `InlineNameInput`'s field and the touch item sheet); a plain filter
  stays one signal (`drive-folder-search.ts`). Keep text typed into a field out
  of machine states: a state's scope remounts on every accepted transition. The selection lives
  in the view that shows it; the context reads it through `registerSelection`
  and never holds a copy.
- `SoupEntityContextMenu` sets `h-full` on its trigger by default; pass
  `as="div" class="h-auto"` when wrapping stacked list rows inside a scroller.
  Grid cards pass `class="grid min-w-0"` instead so a card still fills its
  row. A trigger stops `contextmenu`, so the empty-space create menu
  (`DriveCreateContextMenu`) opens only where no row or card claims the click.
- Desktop filters sit on the second row as one button per group, never behind
  a single Filter menu, and each button's menu reuses the shared filter menu's
  parts; don't hand-build menus in `drive-filter-bar.tsx`. People's Me / My agents / Team agents
  presets ride the contact source (`withCreatorPresets`), so every surface
  that lists People gets them.
- Shared with me's **All** tab reads one Soup query per share source
  (`sharedSections` on the list source, redesign only) instead of the mixed
  feed, so each section pages on its own; a search still reads one feed. Key
  section loops by bucket (`sharedBuckets`), not by the group objects, or
  every page load remounts the sections.
- A sidebar new-folder field hides while its name is written: the folder's
  optimistic row stands in for it (a folder search keeps that row listed,
  `filterFolderTree`), and a failed write shows the field again.
- Item menus (`SoupEntityActionsMenu`) need `GlobalAppStateProvider` and
  `MutationUndoProvider`; the browser fixture stubs both.
- `<Tooltip>` renders an `inline-flex` trigger (`min-width: auto`); pass
  `class="min-w-0 max-w-full"` or `class="min-w-0 flex-1"` around truncated text
  so long filenames ellipsize cleanly instead of overflowing sibling columns.
- `ViewShell.Content` is a block box. Give it `class="flex flex-col"` when
  its children are `min-h-0 flex-1` scrollers, as the touch workspace's are.
  In a block box they grow to their content, never scroll, and the frame
  clips the rest.
- Files in `views/mobile/` must obey FE-70 (`tsx-mobile-view-closed`): no
  `isTouchDevice`, no `touch:`/`not-touch:` modifiers, and shared view helpers
  must live in `views/shared/` or `components/`.

## Related

- Rules: `.agents/rules/web/mobile.md` · `.agents/rules/web/design-system.md` ·
  Docs: `docs/agent-guide/files.md`
