# database-v2

## What it is

The redesigned database editor, shown only behind the `enable-database-v2`
flag. It runs on the same database logic as the old editor.

## Scope

- Owns: v2 `components/`, `views/` and `primitives/`.
- Not here: database logic → `features/database/{core,primitives,context,queries}`;
  UI shared with the old editor → `features/database-shared`; host data →
  `features/block-database/queries`.

## Gotchas

- Never import the old editor's UI: the `components/` and `views/` folders
  of `features/database` (ast-grep `ts-/tsx-database-v2-no-old-editor-ui`). To reuse an old part,
  move it to `features/database-shared` and update its importers.
- Read the flag only through `useDatabaseEditor()` in
  `primitives/database-editor.ts`; while it is `loading`, hosts show their
  skeleton, never the old editor.
