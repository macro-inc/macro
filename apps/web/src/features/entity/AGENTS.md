# Shared entity rows

## ListEntity & drag payloads

- Keep `ListEntity` (`composed/ListEntity.tsx`) layout fields as getters, never
  dynamic spreads, so Solid tracks row updates cleanly.
- `utils/draggable.ts` creates tagged `EntityDragData`; `types/drag.ts`
  validates drop boundaries (keep new draggable types listed; task projects are
  `initiative`, Drive folders are `project`). AI composers convert payloads via
  `lib/core/component/AI/primitives/create-composer-item-drop.ts` and preserve
  source selection; move targets own clearing selection.

## Pull request display

`composed/list-entity/foreign.tsx` exports `CheckStateIcon` and
`checkDurationText` for the PR page's shared check rows. Keep list-row and
PR-page check state and duration rendering consistent; honor terminal conclusions/completion timestamps before unfinished statuses, use days/hours at 24 hours, and show elapsed clocks only for active in-progress runs.
Use `CheckStateIcon` sizes `xs`/`sm`/`md`/`lg` for 12px/14px/16px/18px glyphs; omitted size preserves existing state-specific defaults. Use the standard warning/pending gold Spinner with its current-color track for running rows and static filter icons with animated={false}; keep skipped state markers on their original muted neutral token and preserve pending's existing treatment for other callers.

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
- `bunx playwright test --config src/features/entity/browser-test/playwright.config.ts move-to-folder.browser.e2e.ts`
  for the Move to folder picker
