# Shared entity rows

## Drag payloads

`utils/draggable.ts` creates tagged `EntityDragData`; `types/drag.ts` validates
that boundary for drop targets. Keep newly draggable entity types in its accepted
list. Native task projects use `initiative`; Drive folders use `project`.

AI composers use `lib/core/component/AI/primitives/create-composer-item-drop.ts`
to convert these payloads into mention context. Keep source selection intact
when adding context; movement targets own any selection clearing.

## Pull request display

`composed/list-entity/foreign.tsx` exports `CheckStateIcon` and
`checkDurationText` for the PR page's shared check rows. Keep list-row and
PR-page check state and duration rendering consistent.
Use `CheckStateIcon` sizes `xs`/`sm`/`md`/`lg` for 12px/14px/16px/18px glyphs; omitted size preserves existing state-specific defaults. Use `running` for ring-based check indicators; `pending` preserves the existing dot treatment. Set `animated={false}` for static filter icons; row indicators animate by default. Both use Spinner's contrasting semantic-ink check track.

## Folder writes

Use `moveEntity` or the bounded `moveEntities` and `duplicateEntities` requests
for folder actions. Their effects update maintained Soup lists and supply the
folders for the mounted Drive catalog. A folder copy sends one root per request,
with at most 100 descendants. Pure Soup moves can enter the durable queue.
Mixed moves stay online-only, including when connectivity drops between
chunks, because database and form moves have no Soup prediction. Copy waits
in the current tab for the server to assign an ID. Database duplication uses
the database route.

## Checks

From `apps/web`:

- `bun run test src/features/entity src/lib/core/component/AI/primitives`
- `bun run type-check`
