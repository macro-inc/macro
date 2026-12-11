# OfficeSidePane

## What it is

Shared side pane chrome (`SidePaneFrame` docked on desktop, `SheetPaneFrame`
bottom sheet on phones), framing context (`PaneFrameContext`), shell
(`PaneShell`), and collapsible section (`PaneGroup`) used across office editors.

## Scope

- Owns: `PaneFrameProps`, `SidePaneFrame`, `PaneFrameContext`, and `PaneShell`
  (`frame.tsx`), the phone bottom sheet frame (`sheet.tsx`), and collapsible
  sections (`group.tsx`).
- Not here: editor-specific inspector rows, palettes, comments logic, or device
  detection — keep those in each editor's feature directory.

## Gotchas

- Keep device switches (`isTouchDevice()`/`isMobile()`) in each block entry
  (FE-70), never inside `OfficeSidePane`: callers provide
  `PaneFrameContext.Provider` with `SheetPaneFrame` or `SidePaneFrame`.
- `SidePaneFrame` is the default context value, so standalone mounts render the
  docked `<aside>` without a provider.
- Pass `ariaLabel` and `closeLabel` when the accessible landmark or close
  button label differs from `title` / `"Close"`.
- `SheetPaneFrame` renders a drag handle with no close button and keeps taps
  inside portaled `[data-popper-positioner]` popovers from dismissing the sheet.

## Checks

- Office editor unit and browser suites cover desktop side panes and phone
  bottom sheets.
