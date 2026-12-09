# Entity icons

The framework-independent catalog of permanent entity icons, shared by frontend renderers
and the generator of the backend allowlist. Solid components, picker state, styling and
entity permissions stay in `apps/web/src/features/entity-appearance/`.

- `svg/`: approved original SVG drawings; filenames are persisted icon names.
- `names.json`: append-only names, including aliases and retired icons.
- `aliases.json`: direct mappings from old names to existing drawings.
- `sections.json`: selectable icons, section order, and display nouns.
- `catalog.generated.ts`: generated exports for names, aliases, and sections.

## Recipes

- Add, redraw, retire or rename icons with the
  [icon catalog maintenance guide](../../docs/design/entity-appearance.md#icon-catalog-maintenance).
- Generate catalogs with `tooling/icons/generate-entity-icons.ts`, never by hand; read
  `tooling/icons/AGENTS.md` before changing generation or history validation.

## Checks

From the repository root:

- `bun tooling/icons/generate-entity-icons.ts --check`
- `bun test tooling/icons/generate-entity-icons.test.ts`
- For catalog changes, the frontend, backend and repository checks the maintenance guide
  lists.

## Gotchas

- Keep existing names and SVG bytes stable during moves; never substitute third-party
  artwork.
- Keep retired drawings renderable, but leave them and aliases out of picker sections.
- Keep history checks for both current and historical manifest locations when moving files.
- Keep package exports free of UI framework dependencies; consumers choose SVG rendering
  and lazy loading.
