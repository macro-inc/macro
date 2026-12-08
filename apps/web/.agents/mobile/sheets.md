# Sheets

Read when adding or changing a phone sheet, a touch dialog, a picker, a stacked sheet, or a persistent prompt.

## Build a sheet

- **DO** use `@ui` `Dialog` or `ConfirmDialog` for a dialog; both already become drawers on phones.
- **DO** build any other sheet as `MobileDrawer` (`@components/app/mobile/MobileDrawer`): `Portal`, `Overlay`, `Content`, `Handle`, then the content in `MobileDrawer.ScrollBody`.
- **DON'T** use raw `@corvu/drawer`.
- **DO** size a drawer with `maxHeight` or `targetHeight` (percent of the viewport), not a fixed height class.
- **DO** give every phone drawer a handle; **DON'T** add an X close button.

```tsx
<MobileDrawer side="bottom" open={props.open} onOpenChange={props.onOpenChange}>
  <MobileDrawer.Portal>
    <MobileDrawer.Overlay />
    <MobileDrawer.Content>
      <MobileDrawer.Handle />
      <MobileDrawer.Title class="px-6 pb-3 text-sm font-medium">{props.title}</MobileDrawer.Title>
      <MobileDrawer.ScrollBody>{props.mobileContent}</MobileDrawer.ScrollBody>
    </MobileDrawer.Content>
  </MobileDrawer.Portal>
</MobileDrawer>
```

## Menus inside a sheet

- **DON'T** open a submenu from a sheet; drill in place, with a back row at the top.
- **DO** keep short lists (status, priority) as dropdowns; only searchable lists become a `PickerSheet`.

## Focus

- The sheet focuses itself when it opens; only a text field as its first tab stop keeps focus.
- **DO** name another target with `initialFocusEl` or `onInitialFocus`.
- **DON'T** autofocus a field yourself inside a sheet.
- Focus returns to the opener when a drawer closes.

## Pinned chrome

- **DO** put actions that must stay in reach while the sheet scrolls in pinned chrome between `Handle` and `ScrollBody`.
- **DON'T** add a sticky band inside the scroll body.
- A touch popover split exposes that slot as `drawerHeader` on its panel context; put the pinned row there.
- Content that should fill its sheet calls `fillDrawer` on the panel context, e.g. `panel?.fillDrawer?.(92, { opaque: true })`.

## Picker sheets

`PickerSheet` (`Root`, `Header`, `Search`, `Body`) is the searchable list on phones: full height, stacked over the current sheet, with Cancel, a title, and Done across the top, and no handle.

- **DO** create the draft inside the picker, so each opening starts fresh.
- **DO** apply picks only on Done; Cancel discards the draft.
- **DO** cancel `pointerdown` and `mousedown` on the rows and on the opener, so the search field keeps focus and the keyboard stays up.
- Closing returns focus to the field that had it when the sheet opened.

```tsx
<PickerSheet.Root open={open()} onCancel={close}>
  <PickerSheet.Header title={t('crm.company')} onDone={applyAndClose} doneDisabled={saving() || !draft()} />
  <PickerSheet.Search label="Search" value={query()} onValueChange={setQuery} />
  <PickerSheet.Body>
    <CompanyOptions fillHeight /* … */ />
  </PickerSheet.Body>
</PickerSheet.Root>
```

## Dismissal and navigation

- A backdrop tap only dismisses: `MobileDrawer` swallows the rest of a tap that really closed the sheet, even when the sheet unmounts on close.
- A sheet kept open under a stacked one stays pressable.
- A drag dismissal the owner refuses snaps back.
- **DON'T** add per-sheet delays or click guards against tap-through.
- Sheets, touch dialogs, and `Dropdown` menus close on navigation (`createCloseOnNavigation`).
- **DO** render `DialogClosesOnNavigation` in the root of a raw Kobalte `Dialog` overlay.
- **DO** pass `keepOpenOnNavigation` only when dismissing would discard something the user didn't choose.
- **DO** check `shownPage()` before reopening a sheet after a dialog closes.

## Stacked sheets and Back

- **DO** open a stacked sheet under the first sheet's owner: render it in that sheet's tree, or call `openDialog(Component, props, { owner })` with an owner captured by `getOwner()` while the opener was created.
- Opened anywhere else, its Cancel or Escape also closes the sheet beneath.
- **DO** make every overlay a Kobalte or corvu layer, or handle Escape itself: Android Back sends Escape to the top layer.
- **DO** run a view's own back stack through `useAndroidBackNavigation(() => handled)` from `@core/mobile/androidBack`.

## Persistent prompts

- **DO** show persistent prompts (`toast.custom` with `persistent`) through `useKeyedPersistentToasts`.
- The phone prompt region (`z-mobile-prompt-region`) sits under sheets.
- **DO** add `mobilePromptReach()` (`@core/component/Toast/mobile-prompt-reach`) to the end padding of a page's own scroller when a prompt would cover its last rows.
- **DON'T** set that padding on `<html>`.

## Composer typeaheads

- **DO** pass a composer typeahead or picker's `fullHeight` (content cap plus panel padding) to `floatWithSelection`, so it picks the side with room.

```ts
fullHeight: MAX_CONTENT_HEIGHT + PANEL_DECORATION_HEIGHT,
```

## Phone sheet geometry

Sheet parts live in `@components/app/mobile/` (`SheetGroup`, `SheetRow`, `SheetFooter`).

- **DON'T** draw hairline dividers between fields, groups, or above the footer; `SheetGroup` and `SheetRow` draw none.
- **DO** space groups 16px apart with `flex flex-col gap-4` around the `SheetGroup`s.
- **DON'T** shrink the grabber: `MobileDrawer.Handle` is `pt-3 pb-4` with a `w-9 h-1 rounded-full bg-ink/15` bar.
- **DO** use concentric radii only for the screen, floating sheets (the `mobile-sheet` utility and `--mobile-sheet-radius`), and groups and rows inside sheets: `SheetGroup` is `rounded-3xl bg-panel p-1`, so a row inside is `rounded-[20px]` (`MobileDrawer.Item`).
- **DO** size footer actions with `sheetActionClasses()` from `SheetFooter` and row buttons with `sheetRowButtonClasses()` from `SheetRow`, not generic `Button` sizes; keep sheet geometry out of `Button`.
- **DO** compose phone fields from the existing sheet, row, and wheel parts; selection, permissions, and active-field state belong to the consuming view.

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
