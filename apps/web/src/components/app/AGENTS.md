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

## Side panel sizing

Keep `SidePanel.Layout`'s shared dock width unchanged unless a host passes
`dockedWidth`; the PR page uses 360px to align Details and its file tree.
The shared floating panel remains 320px with the shared 12px inset; PR-owned
floating Details uses an anchored popover instead.

## Inline previews

Pass PreviewPanel's onReturnToList capability from the owning list; details use
that callback instead of interpreting local tab/search history as navigation.

## Mobile detail headers

Collection details without an existing SplitHeaderScope create a pane-owned
scope so the floating header contributes its measured height to the content inset.
MobileHeader.Back prefers an explicit callback, then the owning collection's
return-to-list action, then ordinary split history. Do not decode parent list
search state in a detail route.

## Scroll-driven bottom dock

- Opt a view in with `useScrollDock(scroller)` from `mobile/float-regions/scroll-dock`; let the pane infer active ownership unless a host supplies a guard. The generic dock is the sole production owner of scroll-direction visibility; PR-specific code retains only scroller registration, sheet/restoration guards, and programmatic scroll suppression.
- Keep visibility at FloatRegionHost and reuse scroll-intent direction with the 12px threshold; exclude editor descendants from keyboard scroll intent while respecting noneditable boundaries, and reveal for top, ownership loss/unmount, drawers, keyboard and dock focus.
- Call `suppressProgrammaticScroll()` before imperative jumps/restores or pass a programmatic accessor; clear suppression only on fresh user input.
- Register controlled and uncontrolled MobileDrawer open accessors in the existing float-region registry, including PickerSheet, without document-wide mutation observers.
- Preserve the reserved bottom inset and side navigation; translate the inert hidden dock and non-dock stack together, keep header chrome unchanged and honor reduced motion.

## Picker search

Use PickerSheet.Search for the tall filled search in phone picker bodies and immediate-selection sheets; keep desktop popover searches unchanged.

## PR title drawer

Keep PR lifecycle actions and Ask Macro in separate title-drawer sections with 16px gaps and no dividers. The PR Details drawer retains only its guarded state-appropriate primary action.

## Inline phone fields

Compose inline phone fields from existing sheet parts, row buttons, wheel pickers,
and feature-owned menu components; do not add generic presentation wrappers.
Keep selection, permissions, and active-field state in the consuming view.

## Split router & navigation overlays

- Split router mounts routes before Solid Router updates location; wait for
  location match before acting on missing query params.
- Touch sheets and dialogs must auto-close on navigation via
  `createCloseOnNavigation`.

## Checks

From `apps/web`:

- `bun run test src/components/app src/components/drag-drop`
- `bun run type-check`
