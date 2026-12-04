# Shared entity rows

## ListEntity & drag payloads

- Keep `ListEntity` (`composed/ListEntity.tsx`) layout fields as getters, never
  dynamic spreads, so Solid tracks row updates cleanly.
- `utils/draggable.ts` creates tagged `EntityDragData`; `types/drag.ts`
  validates drop boundaries (keep new draggable types listed; task projects are
  `initiative`, Drive folders are `project`). AI composers convert payloads via
  `lib/core/component/AI/primitives/create-composer-item-drop.ts` and preserve
  source selection; move targets own clearing selection.

## Property display

Use canonical server definition labels at conversion boundaries; shared entity icons accept status/blocked facts, and task hosts compose dependency hover cards.
## Folder writes

Use `moveEntity` or the bounded `moveEntities` and `duplicateEntities` requests
for folder actions. Their effects update maintained Soup lists and supply the
folders for the mounted Drive catalog. A folder copy sends one root per request,
with at most 100 descendants. Pure Soup moves can enter the durable queue.
Mixed moves stay online-only, including when connectivity drops between
chunks, because database and form moves have no Soup prediction. Copy waits
in the current tab for the server to assign an ID. Database duplication uses
the database route.

## Search snippets

A row starts a search hit's text near its first highlight when the highlight
is further in than the row has room for. Email and call rows do it with
`HitSnippet` (`windowSearchMatch`); message rows pass `chars` to
`SearchContent`, which trims the parsed markdown
(`LexicalMarkdown/utils/search-match-window.ts`) so a mention never shows as
raw markup. Measure `chars` (`useCharacterCount`) on a container whose width
does not follow its text, or each trim narrows the row and trims again.

## Checks

From `apps/web`:

- `bun run test src/features/entity src/lib/core/component/AI/primitives`
- `bun run type-check`
- `bunx playwright test --config src/features/entity/browser-test/playwright.config.ts search-snippet.browser.e2e.ts`
  for search rows
- `bunx playwright test --config src/features/entity/browser-test/playwright.config.ts member-address.browser.e2e.ts`
  for where a channel row shows a member's address
