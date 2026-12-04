# Saved views

## What it is

Reusable named view definitions shared by main Tasks, Projects, and Email. This
feature is config-agnostic — consumers own encoding, defaults, and filter
semantics.

## Start here

- `core/saved-view.ts`: resource vocabulary (no transport or UI types).
- `context/saved-views-source.ts`: independent list and detail read contracts.
- `queries/saved-views.ts` + `queries/saved-view-actions.ts`: cursor-paged reads,
  mutations, and `saved_views_changed` push revalidation
  (`queries/saved-view-changes.ts`).
- `primitives/create-saved-view-draft.ts` + `create-saved-view-creation.ts`:
  revision-aware baseline/draft reconciliation and append-only draft lifecycle.
- `views/saved-view-dialogs.tsx` + `views/saved-view-draft-host.tsx`: create/edit
  dialog, leave confirmation, and delete dialog.
- `components/`: presentational forms, sidebar lists, and menu items.

## Scope & boundaries

- Consumer configs live in `features/tasks-view`, `features/projects`, and
  `features/email-view`. Do not migrate CRM's legacy views here.
- Definitions share view configuration only, never entity access (backend owns
  authorization). Icon/color sit on the shared definition outside consumer
  config (`enableEntityAppearance` gates editing, never rendering).
- Keep list and detail hooks independent; resolve the shared GraphQL client
  reactively inside hooks without mounting a feature-local `UrqlProvider`.

## Gotchas

- **Snapshot before adapting:** Snapshot query data before passing it to drafts
  so reconciled Solid stores cannot mutate the confirmed baseline.
- **Revalidation & ordering:** Readers refresh on tab visibility (not window
  focus), gateway reconnect, and `saved_views_changed` pushes. Row order is
  server-owned (`reorderSavedViews`) — show pending moves locally until the list
  refreshes, never splice cached pages. Rebuild cursor chains on membership
  changes.
- **Account fencing & draft guards:** Validate response viewer before exposing
  cached reads after an account switch, discard deferred menu actions on account
  changes, and hide prior definitions on explicit unavailable/account changes
  (keeping them through transient read errors).
- **Leave confirmation:** Confirm leaving dirty new drafts via split router
  `useBeforeLeave` (Discard / Keep editing) and browser unload; clean drafts and
  existing views do not prompt, and never save from the leave prompt.
- **Control traps:** Pass `variant="ghost" size="icon-xs"` explicitly when
  `Dropdown.Trigger` renders `ViewSidebar.Control`. Consumer dialog fields must
  not add nested scroll areas (the form body scrolls as one). Rows must not
  create drag items themselves (desktop list owns the drag provider).

## Checks

From `apps/web`:

- `bun run test src/features/saved-views src/features/tasks-view`
- `bun run type-check`
- `bun run gen-graphql` after schema or document changes

## Related

- `docs/design/saved-views.md` · `docs/architecture/frontend-features.md` ·
  `docs/guides/add-graphql-field.md`
