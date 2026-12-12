# App shell

## Ownership

- Keep item-drag lifecycle in item-drag-sensor.ts: capture the activated pointer, end on primary release, cancel on Escape/blur/lost capture, and clean up even when a subscriber throws. Consume only that drag's release click and retain Alt through drop delivery.
- Report the pointer of every non-item sensor in `ItemDndProvider` (sidebar section handles) through `sensorMove`: the provider hit-tests the active sensor's coordinates, and a sensor that skips it never finds a drop target.
- Use SidePanel.Layout's per-host dockedWidth instead of changing shared defaults; PR floating Details remains an anchored popover.
- Pass PreviewPanel.onReturnToList from the owning list; details never interpret local tab/search history as Back.
- Give collection details without an existing SplitHeaderScope a pane-owned measured header. MobileHeader.Back prefers an explicit callback, then collection return, then split history; never decode parent search state.

## Mobile surfaces

- Keep scroll-direction visibility at FloatRegionHost/useScrollDock; consumers register the scroller, overlay/restoration guards and programmatic-scroll suppression, not another visibility controller.
- Suppress programmatic jumps before scrolling and clear suppression only on fresh user input; reveal the dock at top, ownership loss, overlays, keyboard or dock focus. Preserve the reserved inset and reduced motion.
- Register controlled/uncontrolled MobileDrawer open accessors with the float-region registry, never document-wide mutation observers.
- Use PickerSheet.Search for phone picker bodies; preserve desktop popover search styling.
- Phone sheets leave search focus to a tap (`focusSearch={false}`); desktop menus: `useSearchInputFocus`.
- Keep phone fields composed from existing sheet/row/wheel parts; selection, permissions and active-field state belong to the consuming view.
- Use SheetFooter's sheetActionClasses and SheetRow's sheetRowButtonClasses over generic Button sizes; keep sheet geometry out of Button.
- Auto-close touch sheets/dialogs on navigation with createCloseOnNavigation.

## Navigation

Split routes mount before Solid Router updates location; wait for a location
match before acting on missing query parameters.

- Forward calendar composer preview, failure recovery, and generated-default provenance
  through the split registry; never persist transient callbacks.

## Swipe rows

Give `SwipableRow`'s surface `min-height: 0` only from the start of a fold
until the row has unfolded again. WebKit keeps a zero-minimum grid item at its
old height when the row narrows, and the row then clips its rewrapped content.

## Checks

From `apps/web`, run `bun run test src/components/app src/components/drag-drop`
and `bun run type-check`. In the running app, rotate a phone viewport with
swipe rows open to verify text reflows without clipping.

## Guides

- [Mobile patterns](../../../docs/mobile-ui-patterns.md)
- [PR ownership](../../features/block-pr/AGENTS.md)
