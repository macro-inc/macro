# Layout and chrome

Read when building a mobile view's frame: safe areas, top and bottom insets, the mobile header, bottom chrome, or selection styling.

## Insets and safe areas

- **DO** reserve the top inset with `touch:pt-(--mobile-content-inset-top)` on every full-frame view, including record tabs and loading and error states.
- **DON'T** reserve it with `--safe-top` or a phone-width check; both miss tablets and floating navigation.
- `ViewShell.Header` already reserves it for collection controls.
- **DO** reset `--mobile-content-inset-top` to `0px` on the content subtree when an in-flow header consumes the inset.
- **DO** otherwise pad the scroller with the top and bottom insets, so content scrolls under the chrome.
- **DO** place `MobileTopEdgeFade` where the inset is set; it sizes itself from the inset and draws nothing at 0 or on desktop.
- **DO** take safe areas from `--safe-*`; never measure them or add them again inside a pane.
- **DO** keep fixed overlays outside the app frame between `--safe-left` and `--safe-right`, since a phone's camera column can be a side safe area; only scrims cover the whole screen.
- **DO** call `getSafeAreaInset` only when JS needs the number.

```tsx
<div class="h-full overflow-auto touch:pt-(--mobile-content-inset-top) touch:pb-[calc(var(--mobile-content-inset-bottom,0px)+6rem)]">
  {content}
</div>
```

## Mobile header

`MobileHeader` (`@components/app/mobile-header/mobile-header`) has `Back`, `Title` (which opens its menu), and `trailing` islands (`MobileHeader.Island`, `MobileHeader.Info`).

- **DO** build a new detail header as Back, the title with its menu, and Info; put other actions in the title menu or a sheet.
- **DO** use `MobileBlockHeader` for file blocks.
- **DON'T** render `SplitHeaderLeft`, `SplitHeaderRight`, or `SidePanel.HeaderActionsOutlet` in a mobile view.
- **DO** keep a header's islands when splitting it from a shared one, until someone decides otherwise.
- **DO** wrap header contributions in `HeaderIsland` in views not yet split by platform: the touch header ignores taps outside islands.
- **DO** make every action in a mobile chrome row a `Button variant="ghost" finish="island"` with a 24px glyph, and keep the row's tabs as `PillTabs` pills (FE-75 (design-system)).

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

## Detail beside a list

- Phones show one pane; never open a new split from a mobile view.
- **DO** host a detail shown beside a list on wide touch through `SplitHeaderScope`, which puts the detail's own `MobileHeader` in the pane's top bar.
- **DO** add Back only to a narrow detail.
- **DO** let `MobileHeader.Back` prefer an explicit callback, then the collection's return, then split history; never decode the parent's search state.

## Bottom chrome

- **DO** build bottom chrome with `FloatRegion` or `FloatRegionOrInline` and `px-(--mobile-chrome-gutter) pointer-events-auto`.
- **DO** style it `island` or `glass` and size it with the px `--mobile-chrome-*` tokens.
- **DO** leave show-on-scroll behavior to the float region host; register the scroller instead of adding another visibility controller.
- **DO** register a `MobileDrawer`'s open state with the float-region registry, never a document-wide mutation observer.

## Selection and accent

- **DO** draw selection in ink: a selected pill is `bg-ink text-surface`.
- **DO** keep a selected dock button or drawer row full ink while its siblings dim to `text-ink-extra-muted`, and mark it `aria-current="page"`.
- **DON'T** use accent for selection; accent is for attention only, such as unread dots and filter counts.

## Keep mobile views minimal

- A control appears on mobile only when the mobile view adds it.
- **DO** fall back from desktop-only layouts (board to list) and update the URL to match.
- **DO** wrap content in `Suspense` with a `Skeleton` fallback; never wrap the router or the chrome.
