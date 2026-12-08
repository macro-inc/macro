# Mobile

Read before building or changing any phone or touch UI in the web app, which is also the iOS and Android app.

## Start from an existing surface

- **DO** open the app at phone width first and find the existing surface that solves the same problem (a sheet, the dock, a header island, a list row).
- **DO** read that surface's code and copy how it works.
- **DO** decide the mobile behavior deliberately: a change lands in the desktop view unless the task says otherwise, and the mobile view changes only on purpose (FE-54).
- **DO** ask how the change should behave on phones unless it is obvious.
- **DON'T** drop a feature on phones unless it is desk work, such as managing API keys.

## Platform views (FE-70 (mobile))

Each view has a desktop composition and a mobile composition over shared state, switched once in the view's entry by `isTouchDevice()`.

- **DO** put them at `views/<name>.tsx` and `views/mobile/<name>.tsx`, and shared parts in `views/shared/`.
- **DO** assemble each platform's action set inside its view, so a desktop action can't reach mobile by accident.
- **DO** keep providers, queries, flow tracing, and restoration above the switch, so flipping it loses nothing.
- **DON'T** make a shared part a set of actions; return actions by name and let each view list the ones it shows.
- **DON'T** import from `views/mobile/` anywhere but the entry.
- **DON'T** use a device check outside that switch to change what exists; it may only adapt size, spacing, hover, and event handling.
- **DON'T** build both platforms from one component with `touch:hidden`-style classes; a desktop change then reaches mobile unnoticed.

```tsx
// The view's entry: the only place the device decides what renders.
<Show
  when={isTouchDevice() && composer.isPopover()}
  fallback={<DesktopTaskComposer composer={composer} />}
>
  <MobileTaskComposer composer={composer} templateControls={MobileTaskTemplateControls} />
</Show>
```

To tell adaptation from composition, delete the device check: if both platforms still show the same controls in the same order, it was adaptation and may stay.

The ast-grep rule `tsx-no-device-composition` enforces this.
Its ignore list has permanent "Entries" (the one file per view that holds the switch) and a "Not yet split" baseline.
When you split a view, delete its line from "Not yet split".
Add a file to "Not yet split" only when its split is already a task, named in a comment on that line.

## Detection

- `isTouchDevice()` and the `touch:` variant pick the mobile view, on phones and tablets.
- `isMobile()` and the `mobile:` variant tune that view for phones: touch plus UIKit compact width when available, otherwise a viewport under 640px.
- Both helpers live in `@core/mobile/`.
- **DON'T** use `isPlatform` for layout; it is for native bridges only.

## Hover, tooltips, and touch targets

- **DO** gate hover and press styles with `not-touch:`.
- **DON'T** put anything only behind hover: `HoverCard` renders nothing on touch, so give it a tap path that opens a sheet, as `UserCardTrigger` does.
- **DON'T** show tooltips on touch, including in focused and controlled-open states.
- The `@ui` `Button` already sizes itself for touch (`touch:min-h-9`).
- Touch list rows are `touch:min-h-[44px]`.

## Row press

- **DO** mark the element that paints a row `data-press-surface`, or render it as a `data-soup-entity` row; the shared row press paints the grey and holds it 350ms after release.
- **DO** mark a row that paints its own pressed fill `data-press-surface="self"`.
- **DON'T** add a per-row `active:` tint.
- **DO** act on click for navigation, not on pointer down.
- **DO** call `holdRowPress(event)` (`@components/app/mobile/rowPress`) from the click of a row whose open awaits a split or a load, and call the returned release when the open settles; it keeps the row pressed for at least 500ms.

```tsx
const releaseRowPress = holdRowPress(event);
try {
  await openEntityInSplitFromUnifiedList(entity, { splitHandle: panel.handle /* … */ });
} finally {
  releaseRowPress?.();
}
```

## Long press, gestures, and haptics

- **DO** long-press through `touchHandler(el, () => ({ onLongPress, touchClassName }))` from `@core/directive/touchHandler`; it clears the row press, marks `data-long-press`, and fires `hapticImpact('medium')`.
- Rows that long-press or are `data-soup-entity` draw no WebKit tap highlight.
- **DO** select or drag a scrollable row only after a long press; reorder handles drag after a small move with no hold.
- **DO** make horizontal swipes ignore the left edge, where iOS starts its back swipe.
- **DO** fire `hapticImpact('light')` only when a `SwipableRow` or pull to refresh crosses or backs off its threshold, a dock reorder starts, or a reorder moves a view.
- **DON'T** add haptics to taps or sends, or native-only press animations.

## Platform pitfalls

- **DO** open links with `openExternalUrl` (`@core/util/url`).
- **DO** reserve media size up front in virtual rows and give virtual lists `overscroll-none`: a resize during iOS momentum scroll makes the list jump.
- **DO** build Web Workers on first use, not at module load.
- Touch `glass` and `island` surfaces draw a flat hairline edge; don't add another border.

## Verify

- Check at 390px with touch emulation; width alone doesn't turn on `touch:`.
- Check a touch tablet at desktop width.
- Check Android on an emulator or device when the change touches native chrome, the keyboard, or safe areas.
- Check the keyboard, safe areas, and native menus in the iOS Simulator.
- Check tap and focus bugs on a physical iPhone.

Check: no hover-only action, the shared helpers are used, a device check that changes what exists lives only in the view's entry, and the change was seen at phone width with touch emulation.
