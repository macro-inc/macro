# Shared entity rows

Row details and property layout: [README](README.md).

## ListEntity and drag payloads

- Keep `ListEntity` (`composed/ListEntity.tsx`) layout fields as getters, never
  dynamic spreads, so Solid tracks row updates cleanly.
- `utils/draggable.ts` creates tagged `EntityDragData`; `types/drag.ts`
  validates drop boundaries (keep new draggable types listed; task projects are
  `initiative`, Drive folders are `project`). AI composers convert payloads via
  `lib/core/component/AI/primitives/create-composer-item-drop.ts` and preserve
  source selection; move targets own clearing selection.

## Pull request checks

`composed/list-entity/foreign.tsx` exports `CheckStateIcon` and
`checkDurationText` for `block-pr`'s check rows: change list-row and PR-page
check rendering together. Honor terminal conclusions and completion timestamps
before unfinished statuses; show elapsed clocks only for active runs.

## Folder writes

- Use `moveEntity` or the bounded `moveEntities` and `duplicateEntities`
  requests (`lib/queries/storage/entity-mutations.ts`); their effects update maintained Soup lists and
  the mounted Drive catalog's folders.
- A folder copy sends one root per request, with at most 100 descendants, and
  waits in the current tab for the server-assigned ID.
- Pure Soup moves can enter the durable queue. Mixed moves stay online-only,
  even when connectivity drops between chunks: database and form moves have no
  Soup prediction. Database duplication uses the database route.

## Search snippets

A row starts a hit's text near its first highlight when the highlight is
further in than the row has room for: email and call rows use `HitSnippet`
(`windowSearchMatch`); message rows pass `chars` to `SearchContent`, which
trims the parsed markdown so a mention never shows as raw markup. Measure
`chars` (`useCharacterCount`) on a container whose width does not follow its
text, or each trim narrows the row and trims again.

## Checks

From `apps/web`:

- `bun run test src/features/entity src/lib/core/component/AI/primitives`
