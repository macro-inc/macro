# App shell

## Ownership

- `item-drag-sensor.ts` owns the item-drag lifecycle: capture the activated
  pointer, end on primary release, cancel on Escape/blur/lost capture, and
  clean up even when a subscriber throws. Consume only that drag's release
  click and retain Alt through drop delivery.
- Set panel width with `SidePanel.Layout`'s per-host `dockedWidth`, never by
  changing shared defaults; PR floating Details stays an anchored popover.
- Pass `PreviewPanel.onReturnToList` from the owning list; details never read
  local tab/search history as Back.
- Collection details without a `SplitHeaderScope` get a pane-owned measured
  header. `MobileHeader.Back` prefers an explicit callback, then collection
  return, then split history; never decode parent search state.

## Mobile surfaces

- Scroll-direction dock visibility lives in `FloatRegionHost` / `useScrollDock`;
  consumers register the scroller, overlay/restoration guards, and
  programmatic-scroll suppression, never another visibility controller.
- Suppress programmatic jumps before scrolling; clear suppression only on fresh
  user input. Reveal the dock at top, on ownership loss, overlays, keyboard, or
  dock focus; keep the reserved inset and reduced motion.
- Register `MobileDrawer` open accessors (controlled or not) with the
  float-region registry, never document-wide mutation observers.
- Sheet actions and rows use `sheetActionClasses` / `sheetRowButtonClasses`,
  not Button sizes; selection, permissions, and active-field state belong to
  the consuming view.
- A touch surface not built on `MobileDrawer`, `Dialog`, or `Dropdown` closes
  on navigation through `createCloseOnNavigation`.

## Navigation

- Split routes mount before Solid Router updates location; wait for a location
  match before acting on missing query parameters.
- Forward transient state (calendar composer preview, failure recovery,
  generated-default provenance) through the split registry; never persist
  callbacks.

## Checks

- `bun run test src/components/app src/components/drag-drop` (from `apps/web`)

## Related

- [Mobile patterns](../../../.agents/mobile.md) ·
  [PR ownership](../../features/block-pr/AGENTS.md)
