# Popovers, tooltips, and hover cards

Read when adding a popover, picker panel, tooltip, or hover card anchored to a control.

## Choose the surface

- **Tooltip:** a short text hint for a control, such as an icon button's name or a truncated label.
- **HoverCard:** rich hover content that can hold controls or nested hover cards.
- **Popover:** a panel the user opens and works in, such as a date picker, color picker, or guest list.
- **Menu:** a list of actions or options.

Not for lists of actions: read [menus](menus.md).

## Tooltips

- **DO** give an icon-only Button its hint through Button's `tooltip` prop: a string, or `{ content, placement, disabled, hotkey, shortcut }`.
- **DO** use `<Tooltip label="…">` around a non-button target; pass `hotkey` for a registered hotkey token or `shortcut` for a raw one.
- **DO** use the compound parts (`Tooltip.Root`, `Tooltip.Trigger`, `Tooltip.Portal`, `Tooltip.Content`) when the control itself must be the trigger or the content is more than a string; both forms share one implementation.
- **DO** pass `tabIndex={0}` (or render the trigger as a focusable element) when a non-interactive target needs a keyboard-reachable hint.
- **DON'T** repeat visible text in a tooltip, or stack a tooltip and a hover card on one target (FE-24).
- **DON'T** add document-level observers per trigger; closed or detached tooltips clean up on their own.
- **DON'T** keep a tooltip open through Escape: its layer takes every Escape while shown, so an owner that holds it open still hides it on Escape, or a surrounding dialog would never close.

```tsx
<Tooltip.Root placement="top">
  <Tooltip.Trigger as="time" class="text-xs text-ink-extra-muted" dateTime={props.at}>
    {formatMessageTime(props.at, currentDay())}
  </Tooltip.Trigger>
  <Tooltip.Portal>
    <Tooltip.Content>{formatFullDateTime(props.at)}</Tooltip.Content>
  </Tooltip.Portal>
</Tooltip.Root>
```

## Hover cards

- **DO** use `HoverCard` (`@ui`) with `content` for previews such as a person or entity card; it shares hover timing with other hover cards.
- **DO** use `as="button"` with `triggerAriaLabel` and `triggerOnClick` when the trigger is the one keyboard focus target; touch keeps the button without the preview.
- **DO** set `disabled` while another surface on the same trigger (a popover opened on click) is open, so the two never stack.

## Popovers

`@ui` has no popover wrapper: use `Popover` from `@kobalte/core/popover` with the shared menu surface.

- **DO** wrap `Popover.Content` in `MenuLayer` (`@ui`) so it paints one depth above its opener.
- **DO** give the content `menu-surface z-action-menu`, a width, a viewport cap (`max-w-[calc(100vw-1rem)]`), and `menu-open-animation`.
- **DO** name the popover with `Popover.Title` (`class="sr-only"` when no visible title fits).
- **DON'T** give a popover its own fill, border, radius, or shadow (FE-67).
- **DO** call `event.preventDefault()` in `onOpenAutoFocus` only when focus must stay on the trigger, such as a field the user keeps typing in.

```tsx
<Popover placement="bottom-start">
  <Popover.Trigger as={Button} variant="secondary" size="sm">{label()}</Popover.Trigger>
  <Popover.Portal>
    <MenuLayer>
      <Popover.Content class="menu-surface z-action-menu w-72 max-w-[calc(100vw-1rem)] p-2 menu-open-animation">
        <Popover.Title class="sr-only">{t('calendar.guests')}</Popover.Title>
        {/* picker */}
      </Popover.Content>
    </MenuLayer>
  </Popover.Portal>
</Popover>
```

## Popovers inside a composer or dialog

A composer or dialog root carries `.portal-scope`; a popover opened inside it must mount there to stay in its focus boundary.

- **DO** mount the portal at the closest `.portal-scope`, found from a hidden element rendered beside the trigger.
- **DON'T** mount it on the body, outside the composer's focus boundary.

```tsx
/** Keep nested popovers inside their dialog or composer's focus boundary. */
function ScopedPopoverPortal(props: { children: JSX.Element }) {
  const [searchRef, setSearchRef] = createSignal<HTMLDivElement>();
  const mount = () => searchRef()?.closest<HTMLElement>('.portal-scope') ?? undefined;
  return (
    <>
      <div class="hidden" ref={setSearchRef} />
      <Popover.Portal mount={mount()}>{props.children}</Popover.Portal>
    </>
  );
}
```

In the calendar composer this helper already exists as `EventComposerPopoverPortal`; reuse it there.
