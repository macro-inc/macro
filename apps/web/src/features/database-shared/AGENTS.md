# database-shared

## What it is

Database UI and host contract types that both database editors use
(`features/database` and `features/database-v2`), and that other features
(CRM, forms, database query answers) render: the filter panel, option pills,
property icons, mention labels, mention and project picker props, and
`BoardPositions`.

## Scope

- Owns: presentation parts and types with no editor-specific state.
- Not here: grid, board, timeline and toolbar UI of one editor →
  `features/database/components` or `features/database-v2`.

## Gotchas

- Import only `features/database/{core,primitives,context,queries}`, `@ui`,
  `@property` and other shared modules. Never import
  `features/database/components` or `features/database/views`: the v2 editor
  imports this folder, and its ast-grep rule
  (`ts-/tsx-database-v2-no-old-editor-ui`) only sees its own files.
- Move a part here before the v2 editor uses it; never copy it.
