# Mobile UI patterns

On-demand detail for the path-scoped rule
[`mobile.md`](../../../.agents/rules/web/mobile.md), which keeps the invariants.
This page holds the full contracts, helper names, and examples behind them.

The web app is also the iOS and Android apps. Mobile bugs come from hover-only
UI, taps that drop the keyboard, content under chrome or safe areas, and
WebKit quirks that Chrome emulation never shows.

Before building mobile UI, open the app at phone width and study how existing
surfaces solve the same problem (sheets, the dock, header islands, list rows),
read their code, and follow that pattern rather than inventing a new one.
## Detection and input

- `isTouchDevice()` / `touch:` adapt input (no hover) and pick the mobile
  view, which phones and tablets both get; `isMobile()` / `mobile:` adjust a
  mobile view for phones (touch and UIKit compact width when available,
  otherwise under 640px). Native checks (`isPlatform` in
  `@core/util/platform`) are for native bridges and platform-specific visual
  effects, not layout.
- **FE-70** Give each app view a desktop view in `views/<name>.tsx` and a
  mobile view in `views/mobile/<name>.tsx` over shared state, switched once
  in the view's entry with `<Show when={isTouchDevice()}>`. Parts both views
  render go in `views/shared/`; `features/task-composer` and
  `features/block-email` are the references. Enforced by ast-grep
  `tsx-views-no-mobile-imports`, `tsx-mobile-view-closed`,
  `tsx-mobile-header-only-in-mobile-views`, and `tsx-no-device-composition`,
  CI error. See [platform views](../../../docs/architecture/frontend-features.md#platform-views).
- Never decide by device what exists outside that switch: a shared part adapts
  size, spacing, hover, and event handling only. Delete the device check; if
  both platforms still show the same controls in the same order, it may stay.
- Keep each shared part to one control or one region and assemble action sets
  in the view, so an action added for desktop cannot reach mobile.
- When you split a view, delete its files from the "Not yet split" list in
  `rules/ast-grep/tsx-no-device-composition.yml` and add its entry to the list
  above it. Add a file to "Not yet split" only when its view's split is
  already a task, named in a comment on the file's line; otherwise split it.
- Gate hover and press styles with `not-touch:`; iOS leaves hover stuck.
- No action lives only behind hover. `HoverCard` renders nothing on touch,
  so give it a tap path that opens a sheet, as `UserCardTrigger` does.
- Keep tooltips disabled on touch devices, including focus and controlled-open states.
- Keep `@ui` Button's touch sizing (no `noTouchResize` without cause); rows
  are 44px on touch (`touch:min-h-[44px]`).
- A tappable list row marks the element that paints it `data-press-surface`
  (or sits in a `data-soup-entity` row) and gets the shared press grey from
  `components/app/mobile/rowPress.ts`, with UIKit timing; never add a per-row
  `active:` tint. The grey holds 350ms after a tap; a row whose open can take
  longer (it awaits a split or a load) calls `holdRowPress` from its click to
  keep it until the open settles. A row that must paint its own pressed fill
  marks it `data-press-surface="self"`.
- Long-press goes through the `touchHandler` directive, which ends the row's
  press grey when the long press fires (`clearRowPress`) and marks its element
  `data-long-press`, as context menu triggers are. A `data-soup-entity` row,
  and a long-press element holding a press surface, draw no WebKit tap
  highlight: iOS flashes the long-pressed element's highlight again on later
  taps. On scrollable rows,
  selecting or dragging starts only after a long press; dedicated reorder
  handles instead drag after a small movement with no hold delay and reserve
  scrolling for the rest of the row. Horizontal swipes ignore the left edge
  (iOS back swipe).
- Add no native-only press animation: the iOS and Android apps look and
  respond like a mobile browser, with normal tap feedback. Haptics confirm only
  gestures with no cue under the finger: `hapticImpact('medium')` when a long
  press fires (`touchHandler`, the mobile canvas), and `hapticImpact('light')`
  as a swipe row (`SwipableRow`) or pull to refresh crosses its threshold and
  backs off it, as a dock reorder drag starts, and as each reorder (drag or
  arrow key) moves a view. Taps and sends stay silent. Navigation acts on click so
  held or cancelled touches do nothing. Touch `glass` and `island` surfaces draw a flat
  hairline edge.

## Sheets, menus, and dialogs

- Use `@ui` `Dialog` and `ConfirmDialog`; they become drawers on phones.
  Build other sheets from `MobileDrawer` (`components/app/mobile`), never raw
  `@corvu/drawer`, with content in `MobileDrawer.ScrollBody` and height from
  `maxHeight` / `targetHeight`, never hand-set.
- Phone drawers have a handle and no X; drag, backdrop, or Escape dismiss,
  and focus returns to the opener. No submenus at phone width: drill in
  place with a back row.
- A sheet takes focus itself when it opens, so no row opens wearing a focus
  ring; only a first tab stop that is a text field keeps it. Name another
  target with `initialFocusEl` or `onInitialFocus`, never an autofocus of your
  own.
- Actions that must stay in reach while a sheet scrolls sit in its pinned
  chrome between the handle and `MobileDrawer.ScrollBody`, never in a sticky
  band inside the scroll. A touch popover split exposes that slot as
  `drawerHeader` on its panel context; see `PhoneSheetComposer`. Content that
  grows to fill its sheet (a composer's description) calls `fillDrawer` from
  that context to open at a fixed height; see `MobileTaskComposer`.
- Pick people, projects, tags, or other searchable lists from a touch sheet
  with `PickerSheet` (`components/app/mobile`), not a dropdown: a full-height
  sheet stacked over the current one with Cancel, a title, and Done, and no
  handle or drag. Create the draft or picker session inside it so each opening
  starts fresh, apply it only on Done, let the list fill `PickerSheet.Body`,
  and cancel `pointerdown` and `mousedown` on the rows so the search field
  keeps the keyboard. It hands focus back to the field that had it when it
  opened, so its opener cancels `pointerdown` and `mousedown` too.
  It moves the keyboard into its search as it opens; date sheets pass
  `focusSearch={false}` to hold focus on the sheet until the search is tapped.
  `Property.SheetEditor` (entity and date properties) and `InlineTagsSheetPill`
  use it. Calendar's People picker instead opens a page inside its existing
  composer sheet. Short lists (status, priority) stay dropdowns: on touch,
  property menus leave focus where it was.
- A backdrop tap only dismisses: `MobileDrawer` swallows the rest of that tap,
  so it never presses what the scrim covered, even when the sheet unmounts as
  it closes (a `<Show>` around it, or `openDialog`). It swallows only a tap
  that really closed the sheet, so an owner that keeps its sheet open while
  another is stacked on it leaves that sheet's controls pressable. Don't add
  per-sheet delays or click guards for it. A drag dismissal the owner refuses
  (to confirm a discard, or while an action is pending) snaps the sheet back
  open.
- Sheets, touch dialogs and `Dropdown` menus close themselves when the app
  navigates to another page; don't close them per sheet. An overlay built on
  Kobalte's `Dialog` directly (a full-screen viewer) renders
  `DialogClosesOnNavigation` inside its root instead. Pass
  `keepOpenOnNavigation` only when dismissing does something the user didn't
  choose (discards files shared to the app, records a prompt as dismissed). A sheet that reopens
  after a dialog closes checks `shownPage()` first: a navigation may have
  closed the dialog.
- A sheet opened from another sheet stacks on it under its own scrim, which
  shares the sheets' layer (as Dialog's does), so the sheet beneath dims with
  the page and only the top sheet's handle stands out. Open it under the
  sheet's owner (in its component tree, or `openDialog` with `owner`, as
  `useAddInboxFlow` does): a dialog mounted elsewhere starts its own dismiss
  stack, so its Cancel, Escape or Back also closes the sheet beneath.
- Overlays are Kobalte or corvu layers or handle Escape: Android Back sends
  Escape to the top layer. Own back stacks use `useAndroidBackNavigation`.
- Persistent prompts (`toast.custom` with `persistent`) go to the prompt
  region (`useKeyedPersistentToasts` does it). Its phone layer
  (`z-mobile-prompt-region`) sits under the modal stack, so sheets and the
  pickers on them cover it; a prompt in the transient region, which stays above
  sheets, would cover a sheet's controls.
- A phone page whose last rows a persistent prompt can cover, and which stays
  on screen under it, adds `mobilePromptReach()`
  (`@core/component/Toast/mobile-prompt-reach`, how far above the dock the
  phone's prompts reach, 0 while none shows) to its scroller's end, as the
  phone Calendar settings pages (`CalendarSettingsScroll`) and a channel's
  thread list (its end inset) do, so the rows can scroll out from under it.
  A button floating over that end, such as the channel's Jump to latest, rises
  by the same amount. While `virtualKeyboardVisible()` is true, the keyboard
  covers the fixed prompt stack, so a channel stops adding `mobilePromptReach()`
  and ends right above the composer. `ToastRegion` sets it once a prompt has settled,
  never per animation frame; keep it off `<html>`, whose custom properties
  restyle every element. Touch tablets put prompts in the desktop stack's
  corner, which it does not cover.
- Pass a composer typeahead or picker menu's `floatWithSelection` its
  `fullHeight` (content cap plus panel padding) so it picks the side with room
  for its whole list instead of shrinking below the caret when its first
  render is short.

## Keyboard and focus

- Focus inputs on user intent only, never on mount. On touch, Enter in a
  composer inserts a newline; the send button submits.
- iOS raises the keyboard only for a focus inside the tap. A tap that opens a
  composer or dialog whose field mounts later calls `triggerFocusNewElement`
  in the tap with a selector for that field (`RENAME_FIELD_SELECTOR`,
  `NEW_TASK_TITLE_SELECTOR`), or a create menu item's `raiseKeyboard`;
  popovers and the create menu leave focus with its stand-in. A new rename
  dialog marks its name field with `RENAME_FIELD_ATTRIBUTE`.
- UI over an editor must not take focus: cancel `pointerdown` and
  `mousedown` on its root (`keepEditorFocus` in `TouchSelectionToolbar`) or
  use `usePreserveFocusOnButtonTaps`; mark sibling regions
  `data-keep-keyboard`. Dismiss with `useTouchOutsideToDismissKeyboard`.
- In the iOS app a swipe down into the keyboard dismisses it
  (`SwipeDownDismissKeyboard`). Mark a composer's own text scroll box
  `data-composer-scroll` (a `textarea` counts already): a drag that starts in
  it scrolls the draft, and dismisses only after the text reaches its top.
- Size against the keyboard with `var(--dvh,1dvh)` and
  `var(--virtual-keyboard-height,0px)`, fallback included (Android leaves it
  unset); in JS read `virtualKeyboardVisible()`. Sheets with inputs call
  `scrollToFocusedInput` from the scroll body's `onFocusIn` to reveal only covered
  fields, never to reposition visible fields or scroll the sheet's chrome.
  Native iOS viewport clearance must be remeasured on fold/rotation even when
  the keyboard does not emit another show event.
- Never remount a focused editor (keys on content ids, Suspense around it).
  Collapsed inputs match the focused height (`CollapsedInput`), and hidden
  controls use `hidden`, not `opacity-0`, so neighbors don't jump.

## Layout and chrome

- Reserve `--mobile-content-inset-top` (safe area plus any floating split
  header) with `touch:` on every full-frame view, including loading/error states
  and record tabs; phone width alone and `--safe-top` alone do not cover tablets
  or floating navigation. Use `ViewShell.Header` for collection controls; when
  an in-flow header consumes the inset, reset it to `0px` on its content subtree
  so nested lists/editors do not reserve it again. Otherwise pad the scroller
  with the top and bottom content insets so content scrolls under the chrome.
- Top edge fades (`MobileTopEdgeFade`) size from `--mobile-content-inset-top`
  and draw nothing when it is 0, so panes without a top safe area or floating
  chrome (the iPhone Duo) get no fade; place them where that inset is set.
  They draw only on touch devices: desktop split panes set the inset to their
  in-flow header's height, which would paint a band under the header. A fade
  whose pane reaches a side safe area continues across it, so the Duo's clock
  column matches the pane.
- Safe areas come from the `--safe-*` CSS variables (e.g.
  `bottom-[var(--safe-bottom,0px)]`); `getSafeAreaInset` only when JS needs
  the number. Never measure insets yourself.
- Fixed overlays outside the app frame (sheets, toasts) stay between
  `--safe-left` and `--safe-right`: the iPhone Duo's clock and camera column
  is a right safe area. Only scrims cover the whole screen. Chrome inside a
  pane is already inside the frame's side padding: position it from the pane
  edge with the gutter, never adding `--safe-left` / `--safe-right` again.
- Show a detail beside a list on wide touch through `SplitHeaderScope`, which
  hosts the detail's own mobile header (`MobileEmailThread`,
  `HostedMarkdownHeader`, `MobileAgentSessionHeader`) in the pane's top bar,
  so a detail has one mobile header beside a list and on its own; only a
  narrow detail adds Back. The mobile view may still differ by width with
  `isMobile()`.
- Compose a mobile view's header with `MobileHeader`
  (`components/app/mobile-header`): Back from the shell, a title that opens
  its menu, then explicit trailing islands such as `MobileHeader.Info`. While
  it is mounted nothing else in the pane can add to the header, so never
  render `SplitHeaderLeft` / `SplitHeaderRight`, `HeaderIsland`, or
  `SidePanel.HeaderActionsOutlet` in a mobile view. Headers not yet split
  still wrap their contributions in `HeaderIsland` (the touch header ignores
  taps outside islands). Bottom chrome goes through `FloatRegion` or
  `FloatRegionOrInline` with `px-(--mobile-chrome-gutter)` and
  `pointer-events-auto`. Style it with `island` / `glass`, size it with the
  px `--mobile-chrome-*` tokens (not rem), and use Button's size and finish props;
  an action in a chrome row is `Button variant="ghost" finish="island"`
  ([FE-75](../../../.agents/rules/web/design-system.md)).
- Mark selection with `ink`, never `accent`: a selected pill is `bg-ink
  text-surface`, a selected dock button or drawer row stays at full ink while
  its siblings dim (`text-ink-extra-muted`, `aria-current="page"`). Keep the
  accent for attention — unread dots and filter counts.
- Phones show one pane: open in place or as a front pane, never a new
  split. Desktop-only layouts fall back (board to list) and update the URL.
- Suspense wraps content, never the router or chrome, with a `Skeleton`
  fallback shaped like the content (`Skeleton.Pane` when nothing more
  specific fits); otherwise phones go blank.
- Keep mobile views minimal: a control appears on mobile only when the
  mobile view adds it. A new detail header is Back, the title with its menu,
  and Info; put other actions in the title menu or a sheet so they stay
  reachable. A header split from a shared one keeps the islands it had,
  listed in its mobile view, until someone decides to remove them. Drop a
  feature on phones only when it is desk work (API keys).

## Platform pitfalls

- Construct Web Workers on first use, never at module load: eager module
  workers deadlock iOS WKWebView. Open links with `openExternalUrl`.
- Virtual rows reserve media size up front (resizes during iOS momentum
  scroll jump the list; see `ThreadList`); virtual lists use
  `overscroll-none`.

## Verify

- Check at 390px with touch emulation (width alone doesn't set `touch:`) and
  a tablet (touch at desktop width). Check keyboard, safe areas, and native
  menus in the iOS Simulator and tap/focus bugs on a physical iPhone
  (`apps/web/AGENTS.md`); Android per `docs/development/android.md`.

Check: no hover-only actions, the helpers above are used, a device check that
changes what exists lives only in the view's entry, and the change was seen at
phone width with touch emulation.
