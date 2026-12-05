# App shell

## Item dragging

`ItemDragAndDrop.tsx` supplies the shared item drag context. Keep lifecycle logic
in `item-drag-sensor.ts`: capture the activated mouse pointer, end on primary
release, and cancel on Escape, blur, lost capture or pointer cancellation.
Cleanup must clear the sensor and overlay even if a drop subscriber throws.

Consume the release click after an activated drag so pointer capture cannot
open the source row; a new pointer press or keyboard click must remain normal.
Keep Alt pressed through drop delivery; reset it on keyup or blur, not before
subscribers decide whether the operation copies or moves.

## Inline phone fields

Compose inline phone fields from existing sheet parts, row buttons, wheel pickers,
and feature-owned menu components; do not add generic presentation wrappers.
Keep selection, permissions, and active-field state in the consuming view.

## Split router & navigation overlays

- Split router mounts routes before Solid Router updates location; wait for
  location match before acting on missing query params.
- Touch sheets and dialogs must auto-close on navigation via
  `createCloseOnNavigation`.

## Swipe rows

Give `SwipableRow`'s surface `min-height: 0` only from the start of a fold
until the row has unfolded again. WebKit keeps a zero-minimum grid item at its
old height when the row narrows, and the row then clips its rewrapped content.

## Checks

From `apps/web`:

- `bun run test src/components/app src/components/drag-drop`
- `bun run type-check`
- Swipe row reflow in Chromium and WebKit (`bunx playwright install webkit`
  once): `bunx playwright test --config src/components/app/mobile/browser-test/playwright.config.ts swipe-row-reflow`
