# Entity appearance

Shared icon and 12-color palette editing for routines, Markdown docs, snippets,
task projects, forms, databases, and saved views. Not here: navigation icons,
task statuses, uploads, and catalog generation (`tooling/icons/AGENTS.md`).

## Start here

- `entity-appearance.tsx` + `appearance-dialog.tsx`: the lazy editor launcher
  and production mutation wiring; `appearance-menu.tsx`: the device switch.
- `core/`: eligibility, the `@macro-inc/entity-icons` catalog, grid traversal.
- `primitives/create-appearance-editor.ts`: immediate picks and guarded async
  settlement; `create-recent-icons.ts`: account-scoped recents.
- `queries/save-entity-appearance.ts`: `setEntityAppearance`, per-service
  routing, optimistic patches, and rollback.

## Recipes

- Catalog icons: `docs/design/entity-appearance.md#icon-catalog-maintenance`.
- Wire schema changes: `bun run gen-api` from `apps/web`; never hand-write
  appearance DTOs.

## Gotchas

- Gate editor entry points with `enable-entity-appearance`; when off, close
  open pickers but keep rendering saved appearance and API access. Appearance
  writes never touch content recency or notify.
- Each pick (icon, emoji, color, Remove) applies at once without closing;
  dismissing never undoes it. Retired icons keep rendering but leave recents
  and choices. An unknown wire color falls back to the type color without
  dropping a valid icon.
- Serialize writes per entity and roll back failures without overwriting newer
  edits. Saved-view writes capture the cache generation before reading and
  fence confirmed REST writes against older GraphQL answers.
- Keep initiative list queries on server-backed fields: cache-only Mail fields
  break cache hits and optimistic icons.
- Keep editable header icons outside breadcrumb buttons (read-only stays
  inside). Documents pass identity via `MarkdownDocument`'s `entity` accessor.
  Public metadata never mounts authenticated preview queries.
- Catalogs and search use `virtua`; pin focused choices across scrolling and
  Recent reordering.

## Checks

From `apps/web`:

- `bun run test src/features/entity-appearance`
- `bunx playwright test --config src/lib/graphql-cache/worker/browser-test/appearance-write.playwright.config.ts --project chromium`

Docs: `docs/design/entity-appearance.md`.
