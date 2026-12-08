# Mobile

How to build phone and touch UI: the helpers, sheets, keyboard, chrome, and
side panel behind [`mobile.md`](../../../.agents/rules/web/mobile.md) (rule),
plus FE-75 (design-system) for chrome actions. The platform-view structure
(FE-70 (mobile)) is owned by
[platform views](../../../docs/architecture/frontend-features.md#platform-views);
WKWebView and native quirks by [native](native.md).

Before building, open the app at phone width, find the existing surface that
solves the same problem (sheet, dock, header island, list row), read its code,
and copy it.

## Detection and input

- FE-70 (mobile): `features/task-composer` (`compose-task.tsx`) and
  `features/block-email` (`EmailBlockAdapter.tsx`) are the references. Split
  views list their entry in `rules/ast-grep/tsx-no-device-composition.yml`
  above "Not yet split"; add a file to "Not yet split" only when its split is
  already a task, named in a comment on that line.
- Device check test: delete it; if both platforms still show the same controls
  in the same order, it was adaptation and may stay.
- `isTouchDevice()` and `isMobile()` live in `@core/mobile/`; `isMobile()` is
  touch plus UIKit compact width when available, else under 640px.
- Give a `HoverCard` a tap path that opens a sheet, as `UserCardTrigger` does.
  Tooltips stay off on touch in focus and controlled-open states too.
- `@ui` Button already sizes itself for touch (`touch:min-h-9`); list rows are
  `touch:min-h-[44px]`.
- Row press: mark the element that paints the row `data-press-surface` (or use
  a `data-soup-entity` row); `rowPress.ts` paints the grey and holds it 350ms.
  A row whose open awaits a split or load calls `holdRowPress(event)` from its
  click and calls the returned release when the open settles
  (`src/features/next-soup/soup-view/soup-view.tsx`). A row that paints its own
  pressed fill marks `data-press-surface="self"`.
- Long-press: `touchHandler(el, () => ({ onLongPress, touchClassName }))`
  (`@core/directive/touchHandler`); it clears the row press (`clearRowPress`),
  marks `data-long-press`, and fires `hapticImpact('medium')`. Rows that
  long-press or are `data-soup-entity` draw no WebKit tap highlight.
- On scrollable rows, select or drag only after a long press; reorder handles
  drag after a small move with no hold. Horizontal swipes ignore the left edge
  (iOS back swipe).
- Haptics: `hapticImpact('light')` only when a `SwipableRow` or pull to refresh
  crosses or backs off its threshold, a dock reorder starts, or a reorder moves
  a view. Taps and sends stay silent.
- Touch `glass` and `island` surfaces draw a flat hairline edge.

## Sheets, menus, and dialogs

- Build sheets as `MobileDrawer` (`components/app/mobile/MobileDrawer.tsx`):
  `Portal`, `Overlay`, `Content`, `Handle`, then content in
  `MobileDrawer.ScrollBody`. `@ui` `Dialog` / `ConfirmDialog` already become
  drawers on phones.
- Instead of a submenu, drill in place with a back row. Focus returns to the
  opener when a drawer closes.
- Focus: the sheet focuses itself; only a text field as first tab stop keeps
  focus. Name another target with `initialFocusEl` or `onInitialFocus`, never
  your own autofocus.
- Actions that stay in reach while the sheet scrolls go in pinned chrome
  between `Handle` and `ScrollBody`, never a sticky band in the scroll. A touch
  popover split exposes that slot as `drawerHeader` on its panel context
  (`MobileEventForm`); content that fills its sheet calls `fillDrawer`
  (`MobileTaskComposer`).
- `PickerSheet` (`Root`, `Header`, `Search`, `Body`) for searchable lists:
  full height, stacked over the current sheet, Cancel/title/Done, no handle.
  Create the draft inside it so each opening starts fresh; apply only on Done;
  cancel `pointerdown` and `mousedown` on rows (and on its opener) so the field
  keeps the keyboard. Users: `Property.SheetEditor`, `InlineTagsSheetPill`,
  `routine-knob-entity.tsx`. Short lists (status, priority) stay dropdowns.
- Backdrop taps only dismiss: `MobileDrawer` swallows the rest of a tap that
  really closed the sheet, even when it unmounts on close; a sheet kept open
  under a stacked one stays pressable. A drag dismissal the owner refuses snaps
  back. Add no per-sheet delays or click guards.
- Sheets, touch dialogs, and `Dropdown` menus close on navigation. A raw
  Kobalte `Dialog` overlay renders `DialogClosesOnNavigation` in its root.
  Pass `keepOpenOnNavigation` only when dismissing discards something the user
  didn't choose. A sheet reopening after a dialog checks `shownPage()` first.
- Stacked sheet: open it under the first sheet's owner (in its tree, or
  `openDialog` with `owner`, as `useAddInboxFlow` does), or its Cancel/Escape
  also closes the sheet beneath.
- Own back stacks use `useAndroidBackNavigation` (Android Back sends Escape to
  the top layer).
- Persistent prompts (`toast.custom` with `persistent`) go through
  `useKeyedPersistentToasts`; the phone region (`z-mobile-prompt-region`) sits
  under sheets. A page whose last rows a prompt covers adds
  `mobilePromptReach()` (`@core/component/Toast/mobile-prompt-reach`) to its
  scroller's end (`CalendarSettingsScroll`); never set it on `<html>`.
- A composer typeahead or picker passes `floatWithSelection` its `fullHeight`
  (content cap plus panel padding) so it picks the side with room.

## Phone sheet geometry

Sheet parts live in `src/components/app/mobile/` (`SheetGroup`, `SheetRow`,
`SheetFooter`, gallery page `MobileSheetParts.docs.tsx`).

- No hairline dividers between fields, groups, or above the footer;
  `SheetGroup` and `SheetRow` draw none.
- Groups sit 16px apart: `flex flex-col gap-4` around the `SheetGroup`s.
- Keep the grabber roomy: `MobileDrawer.Handle` is `pt-3 pb-4` with a
  `w-9 h-1 rounded-full bg-ink/15` bar; don't shrink it.
- Concentric radii only for the screen, floating sheets (`mobile-sheet`
  utility, `--mobile-sheet-radius` in `index.css`), and groups and rows inside
  sheets: `SheetGroup` is `rounded-3xl bg-panel p-1`, so a row inside is
  `rounded-[20px]` (`MobileDrawer.Item`).
- Row and action sizing helpers: [`src/components/app/AGENTS.md`](../src/components/app/AGENTS.md).

From `src/components/app/mobile/MobileSheetParts.docs.tsx`:

```tsx
<div class="mobile-sheet flex h-[420px] flex-col overflow-hidden bg-menu text-ink">
  <MobileDrawer.Handle />
  <div ref={setScroller} class="min-h-0 flex-auto overflow-y-auto px-5 pb-1">
    <div class="flex flex-col gap-4"> {/* ✅ gap between groups, no dividers */}
      <SheetGroup aria-label={label}>
        <SheetRow icon={<ClockIcon class="size-4" />}>…</SheetRow>
      </SheetGroup>
    </div>
  </div>
  <SheetFooter scrollElement={scroller}>
    <Button variant="primary" size="lg" class={sheetActionClasses()} fullWidth>…</Button>
  </SheetFooter>
</div>
```

## Keyboard and focus

- A tap that opens a dialog or composer whose field mounts later raises the
  keyboard in the tap with `triggerFocusNewElement(selector)`
  (`@core/directive/focusInput`; selectors such as `RENAME_FIELD_SELECTOR`,
  `NEW_TASK_TITLE_SELECTOR`), or a create menu item's `raiseKeyboard`. A new
  rename dialog marks its field `RENAME_FIELD_ATTRIBUTE`.
- UI over an editor cancels `pointerdown` and `mousedown` on its root
  (`keepEditorFocus` in `TouchSelectionToolbar`; why:
  [native](native.md#editor-overlays-cancel-pointerdown-and-mousedown)) or uses
  `usePreserveFocusOnButtonTaps`; sibling regions get `data-keep-keyboard`.
  Dismiss with `useTouchOutsideToDismissKeyboard`.
- iOS swipe-down dismisses the keyboard (`SwipeDownDismissKeyboard`); mark a
  composer's own scroll box `data-composer-scroll` (a `textarea` already
  counts) so a drag there scrolls the draft first.
- In JS read `virtualKeyboardVisible()`. Sheets with inputs call
  `scrollToFocusedInput` from the scroll body's `onFocusIn`, which reveals only
  covered fields. Remeasure iOS viewport clearance on fold or rotation.
- Collapsed inputs match the focused height (`CollapsedInput`).

From `src/features/entity/bulk-edit/BulkEditEntityModal.tsx`:

```tsx
export const openBulkEditModal = (session: BulkEditSession) => {
  // ✅ inside the tap, before the field exists
  if (session.view === 'rename')
    triggerFocusNewElement(RENAME_FIELD_SELECTOR, { touchOnly: true });
  setModalOpen(true);
  setGlobalSession(session);
};
// ❌ focusing the field in onMount: iOS won't raise the keyboard
```

## Layout and chrome

- Reserve the top inset with `touch:pt-(--mobile-content-inset-top)` on every
  full-frame view, record tabs included; `--safe-top` or phone width alone
  misses tablets and floating navigation. `ViewShell.Header` already does it
  for collection controls.
  When an in-flow header consumes it, reset the variable to `0px` on its
  content subtree; otherwise pad the scroller with the top and bottom insets so
  content scrolls under the chrome.
- `MobileTopEdgeFade` sizes from that inset, draws nothing at 0 and nothing on
  desktop; place it where the inset is set.
- Fixed overlays outside the app frame stay between `--safe-left` and
  `--safe-right` (a phone's camera column can be a side safe area); only scrims
  cover the screen. Use `getSafeAreaInset` only when JS needs the number.
- A detail beside a list on wide touch goes through `SplitHeaderScope`, which
  hosts the detail's own `MobileHeader` in the pane's top bar
  (`MobileEmailThread`, `HostedMarkdownHeader`, `MobileAgentSessionHeader`);
  only a narrow detail adds Back.
- `MobileHeader` (`components/app/mobile-header`): `Back`, `Title` (opens its
  menu), and `trailing` islands (`MobileHeader.Island`, `MobileHeader.Info`).
  File blocks use `MobileBlockHeader`. A new detail header is Back, title with
  menu, and Info; other actions go in the title menu or a sheet. A header
  split from a shared one keeps its islands until someone decides otherwise.
- A mobile view never renders `SplitHeaderRight` or
  `SidePanel.HeaderActionsOutlet` either. Headers whose views are not yet split
  still wrap contributions in `HeaderIsland`: the touch header ignores taps
  outside islands.
- Selection in ink: a selected pill is `bg-ink text-surface`; a selected dock
  button or drawer row stays full ink while siblings dim
  (`text-ink-extra-muted`, `aria-current="page"`). Accent is for attention
  only: unread dots, filter counts.
- Bottom chrome: `FloatRegion` or `FloatRegionOrInline` with
  `px-(--mobile-chrome-gutter) pointer-events-auto`, styled `island` / `glass`,
  sized with px `--mobile-chrome-*` tokens; actions per FE-75 (design-system).
- Desktop-only layouts fall back (board to list) and update the URL.
- Drop a feature on phones only when it is desk work (API keys).

From `src/features/routines/views/mobile/routine-editor-header.tsx`:

```tsx
<MobileHeader
  trailing={
    <Show when={props.actions}>
      {(actions) => (
        <MobileHeader.Island class="size-10 justify-center !px-0">
          {actions()}
        </MobileHeader.Island>
      )}
    </Show>
  }
>
  <MobileHeader.Back onBack={props.onBack} />
  <MobileHeader.Title label={props.name} icon={<ClockIcon class="size-4" />} />
</MobileHeader>
```

## Side panel

`src/components/app/side-panel/SidePanel.tsx` (`SidePanel.Layout`,
`SidePanel.Section`, `SidePanel.Toggle`) decides placement; hosts only register
sections.

- Narrow means `isMobile() || zoneCtx.size() < NARROW_THRESHOLD_PX` (1224px of
  the pane, not the window).
- The header toggle (`SidePanelHeaderToggle`, "Show details" / "Hide details")
  renders at every width; touch shows it as an Info island.
- Details stay in the panel at every width; never move sections into the page
  for narrow layouts.
- Wide desktop docks the panel as a `Resize.Panel`; narrow desktop overlays the
  content (`absolute inset-0 … bg-surface`) with a ghost "Back to content"
  button above `SidePanelOutlet`; touch opens a bottom `MobileDrawer`.
- Panel widths: [`src/components/app/AGENTS.md`](../src/components/app/AGENTS.md).

## Platform pitfalls

- Web Workers and other WKWebView traps: [native](native.md).
- Open links with `openExternalUrl`.
- Virtual rows reserve media size up front (`ThreadList`) and virtual lists use
  `overscroll-none`: resizes during iOS momentum scroll jump the list.

## Verify

- 390px with touch emulation (width alone doesn't set `touch:`), and a touch
  tablet at desktop width.
- Keyboard, safe areas, and native menus in the iOS Simulator; tap and focus
  bugs on a physical iPhone; Android per
  [android](../../../docs/development/android.md).

Check: no hover-only action, the helpers above are used, a device check that
changes what exists lives only in the view's entry, and the change was seen at
phone width with touch emulation.
