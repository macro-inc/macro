# Entity appearance

## What it is

Shared icon and 12-color tag-palette editing for routines, Markdown docs,
snippets, task projects (initiatives), forms, databases, and saved views.

## Start here

- `entity-appearance.tsx` + `appearance-dialog.tsx`: lazy editor launcher,
  header trigger, and production mutation composition.
- `appearance-menu.tsx`: desktop (`views/`) vs touch (`views/mobile/`) switch.
- `core/appearance.ts` + `core/catalog.ts` + `core/picker-grid.ts`: eligibility,
  `@macro-inc/entity-icons` catalog projection, and virtual grid traversal.
- `primitives/create-appearance-editor.ts` + `create-recent-icons.ts`: immediate
  picks, guarded async settlement, and account-scoped recents.
- `queries/save-entity-appearance.ts` + `queries/appearance.ts` +
  `queries/pending-appearance.ts`: Soup GraphQL (`setEntityAppearance`) and
  service-specific routing, optimistic patches, and rollback.

## Scope & boundaries

- Owns: picker UI, immediate editing state, and appearance mutation orchestration.
- Not here: category/navigation icons, task statuses, uploads, or icon catalog
  generation (`tooling/icons/AGENTS.md`, `packages/entity-icons/sections.json`).

## Recipes

- Adding/changing catalog icons: follow
  `docs/design/entity-appearance.md#icon-catalog-maintenance`.
- Wire schema changes: run `bun run gen-api` from `apps/web`; never hand-write
  appearance DTOs.

## Gotchas

- **Rollout flag:** Gate editor entry points with `enableEntityAppearance`
  (`enable-entity-appearance`); when off, close open pickers but keep saved
  appearance rendering and API/SDK access intact. Never touch content recency or
  emit notifications on appearance writes.
- **Immediate picks & unknowns:** Each icon/emoji/color/Remove pick applies
  immediately without closing; dismissal never undoes a pick. Keep retired
  icons/aliases rendering while filtering them out of recents/picker choices.
  Handle unknown wire icon/color kinds independently (unknown color falls back
  to type color without dropping a valid icon).
- **Cache fencing & serialization:** Serialize writes per entity, keep mutations
  account-scoped, and roll back failures without overwriting newer edits. For
  saved-view writes, capture cache generation before reading and fence confirmed
  REST writes against older GraphQL responses. Keep initiative list queries on
  server-backed fields (cache-only Mail fields break cache hits/optimistic icons).
- **Host integration:** Keep editable header icons outside breadcrumb navigation
  buttons (read-only/flag-off stay inside). Pass document identity via
  `MarkdownDocument` context's `entity` accessor, not legacy block metadata.
  Render public metadata without mounting authenticated preview queries.
- **Virtualization:** Use `virtua` for catalogs/search and pin focused choices
  across scrolling and Recent reordering.

## Checks

From `apps/web`:

- `bun run check` and `bun run test src/features/entity-appearance`
- `bunx playwright test --config src/lib/graphql-cache/worker/browser-test/appearance-write.playwright.config.ts --project chromium`

## Related

- `docs/design/entity-appearance.md` · `tooling/icons/AGENTS.md`
