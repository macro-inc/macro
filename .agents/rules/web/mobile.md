---
description: "Mobile UI uses the shared touch helpers, chrome, and sheets."
paths:
  - "apps/web/src/**/[Mm]obile*/**"
  - "apps/web/src/lib/core/mobile/**"
  - "apps/web/src/**/*[Mm]obile*.tsx"
  - "apps/web/src/**/*[Tt]ouch*.tsx"
  - "apps/web/src/**/*[Dd]rawer*.tsx"
  - "apps/web/src/**/*[Ss]heet*.tsx"
globs: "apps/web/src/**/[Mm]obile*/**,apps/web/src/lib/core/mobile/**,apps/web/src/**/*[Mm]obile*.tsx,apps/web/src/**/*[Tt]ouch*.tsx,apps/web/src/**/*[Dd]rawer*.tsx,apps/web/src/**/*[Ss]heet*.tsx"
alwaysApply: false
---

# Build mobile UI with the shared touch helpers

The web app is also the iOS and Android apps; copy how existing surfaces work at phone
width. Contracts and examples: [mobile UI patterns](../../../apps/web/docs/mobile-ui-patterns.md).

## Detection and input

- `isTouchDevice()` / `touch:` pick the mobile view (phones and tablets); `isMobile()` /
  `mobile:` tune it for phones; `isPlatform` is for native bridges, never layout.
- **FE-70** Each view has `views/<name>.tsx` and `views/mobile/<name>.tsx` over shared
  state, switched once in its entry by `isTouchDevice()`; shared parts go in
  `views/shared/` (ast-grep `tsx-no-device-composition` and three more). See
  [platform views](../../../docs/architecture/frontend-features.md#platform-views).
  Splitting a view moves its files off that rule's "Not yet split" list.
- Outside that switch a device check adapts size, spacing, hover, and events, never what
  exists; assemble action sets in the view so a desktop action can't reach mobile.
- Gate hover and press styles with `not-touch:`; nothing lives only behind hover
  (`HoverCard` renders nothing on touch); tooltips stay off on touch.
- Touch rows are 44px and press through `data-press-surface` and `rowPress.ts`, never a
  per-row `active:` tint; long-press goes through `touchHandler`; navigation acts on click.
- No native-only press animation; haptics only for gestures with no cue under the finger.

## Sheets, keyboard, and focus

- Use `@ui` `Dialog` / `ConfirmDialog` or `MobileDrawer`, never raw `@corvu/drawer`;
  height from `maxHeight` / `targetHeight`. Phone drawers have a handle, no X, and no
  submenus. Searchable pickers use `PickerSheet`; short lists stay dropdowns.
- Sheets take focus themselves and close on navigation and backdrop taps; add no
  per-sheet guards. Open a stacked sheet under its owner. Overlays are Kobalte or corvu
  layers or handle Escape (Android Back). Persistent prompts use the prompt region.
- Focus inputs on user intent only; on touch, Enter in a composer is a newline. iOS
  raises the keyboard only for a focus inside the tap (`triggerFocusNewElement`).
  UI over an editor never takes focus (`keepEditorFocus`, `data-keep-keyboard`).
- Size with `var(--dvh,1dvh)` and `var(--virtual-keyboard-height,0px)`, fallbacks
  included. Never remount a focused editor; hide controls with `hidden`, not `opacity-0`.

## Layout and chrome

- Full-frame views reserve `--mobile-content-inset-top` with `touch:` (loading and error
  states too); `--safe-*` supplies safe areas, never measured or re-added inside a pane.
- Headers use `MobileHeader`, never `SplitHeaderLeft` or `HeaderIsland`; actions: FE-75.
- Keep mobile views minimal: a control appears only when the mobile view adds it.
  Selection is `ink`, never `accent`. Phones show one pane, never a new split.
- Suspense wraps content with a `Skeleton` fallback, never the router or chrome. Build
  Web Workers on first use; virtual rows reserve media size up front.

Check: 390px with touch emulation, a touch tablet, and the iOS Simulator.
