# Saved views

Reusable named view definitions shared by Tasks, Projects, and Email. Config
agnostic: consumers (`tasks-view`, `projects`, `email-view`) own encoding,
defaults, and filter semantics. Don't migrate CRM's legacy views here.

## Start here

- `core/saved-view.ts`: resource vocabulary, no transport or UI types.
- `context/saved-views-source.ts`: independent list and detail read contracts.
- `queries/saved-views.ts` + `saved-view-actions.ts`: cursor-paged reads,
  mutations, and `saved_views_changed` push revalidation.
- `primitives/create-saved-view-draft.ts`: revision-aware baseline and draft
  reconciliation; `create-saved-view-creation.ts`: the draft lifecycle.

## Boundaries

- Definitions share view configuration, never entity access: the backend owns
  authorization. Icon and color sit on the definition outside consumer config.
- Keep list and detail hooks independent; resolve the shared GraphQL client
  inside hooks, never a feature-local `UrqlProvider`.

## Gotchas

- Snapshot query data before passing it to drafts, so reconciled Solid stores
  can't mutate the confirmed baseline.
- Readers refresh on tab visibility (not window focus), gateway reconnect, and
  `saved_views_changed`. Row order is server-owned (`reorderSavedViews`): show
  pending moves locally, never splice cached pages.
- After an account switch, validate the response viewer before exposing cached
  reads and discard deferred menu actions. Hide prior definitions on explicit
  unavailable, but keep them through transient read errors.
- Dirty new drafts confirm leaving via `useBeforeLeave` and browser unload;
  clean drafts and existing views never prompt, and the prompt never saves.
- Pass `variant="ghost" size="icon-xs"` when `Dropdown.Trigger` renders
  `ViewSidebar.Control`. Dialog fields add no nested scroll areas, and rows
  create no drag items (the desktop list owns the drag provider).

## Checks

From `apps/web`:

- `bun run test src/features/saved-views src/features/tasks-view`
- `bun run gen-graphql` after schema or document changes

Docs: `docs/design/saved-views.md`.
