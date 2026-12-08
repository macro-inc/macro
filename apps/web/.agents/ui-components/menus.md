# Menus

Read when adding or changing a dropdown, More menu, context menu, multiselect filter, or submenu.

## Build menus from Dropdown

`Dropdown` (`import { Dropdown } from '@ui'`) is the menu for buttons and header actions.
Its parts: `Trigger`, `Content`, `Group`, `GroupLabel`, `Item`, `Separator`, `Sub`, `SubTrigger`, `SubContent`, `RadioGroup`, `RadioItem`, `CheckboxItem`, `MultiSelectItem`, `CopyItem`, and `ItemIndicator`.

- **DO** use `Dropdown.Trigger` as the button: it renders a `Button` (default `variant="secondary" size="sm"`) and takes Button props such as `variant`, `size`, `tooltip`, and `aria-label`.
- **DO** put items in `Dropdown.Group`; `Dropdown.Content` separates consecutive groups with a divider and portals itself, so add no `Portal`.
- **DO** set the menu's width and text size on `Dropdown.Content` (`class="min-w-56"`, `text-xs`); rows inherit the text size.
- **DO** use `disabledReason` on an item that cannot run: the row stays reachable and explains why in a tooltip on desktop and a second line on touch.
- **DON'T** use `disabled` when the user needs to know why; Kobalte skips disabled rows, so keyboard users never reach the reason.
- **DO** end a single-select row with `SingleSelectCheck` (`@ui`) after the label.
- **DO** use `Dropdown.CheckboxItem` for independent on/off settings and `Dropdown.MultiSelectItem` for options of a filter.
- **DON'T** restyle rows, fills, or the content surface; every dropdown and context menu shares the same items and padded groups and varies only the root, trigger, and content composition.

```tsx
<Dropdown placement="bottom-end">
  <Dropdown.Trigger variant="ghost" size="icon-sm" aria-label={t('view.sort')} tooltip={t('view.sort')}>
    <SortIcon class="size-4" />
  </Dropdown.Trigger>
  <Dropdown.Content class="min-w-48">
    <Dropdown.Group>
      <For each={options}>
        {(option) => (
          <Dropdown.Item onSelect={() => props.onChange(option.value)}>
            <span class="flex-1 truncate">{option.label}</span>
            <SingleSelectCheck active={props.value() === option.value} />
          </Dropdown.Item>
        )}
      </For>
    </Dropdown.Group>
  </Dropdown.Content>
</Dropdown>
```

## Context menus

- **DO** build right-click menus with Kobalte's `ContextMenu` and the shared parts from `@core/component/ContextMenu`: `ContextMenuContent`, `MenuItem`, `MenuGroup`, `MenuSeparator`, `SubTrigger`, and `CopyMenuItem`.
- **DO** give a context-menu action the same label and glyph as the same action in the header More menu and the mobile action sheet.

```tsx
<ContextMenu>
  <ContextMenu.Trigger>{/* row */}</ContextMenu.Trigger>
  <ContextMenu.Portal>
    <ContextMenuContent>
      <CopyMenuItem text={t('entityActions.copyLink')} icon={LinkIcon} onCopy={copyLink} />
    </ContextMenuContent>
  </ContextMenu.Portal>
</ContextMenu>
```

## Multiselect filters

Use `Dropdown.MultiSelectItem` for the options of a filter group, never for independent settings.

- Clicking a row or its checkbox, or pressing Space, toggles only that option and keeps the menu open.
- Enter adds the option and closes the menu.
- Shift-click, Shift+Enter, or the row's **Only** button replaces that group's selection with the option and keeps the menu open, even when it is already the only selection.
- **DO** replace only this group's selection in `onOnly`; other filter groups stay unchanged.
- **DO** have **Only** also clear persisted selections that are missing from the current options.
- **DO** pass `selectedIds` from a dynamic `ListFilterDropdown` caller so hidden values stay known, and `onGroupSelectionChange` when persistence is deferred so a whole group is written once.
- **DO** keep input focus in a searchable filter and apply Enter and Shift+Enter to the highlighted result; a `createOption` turns typed text no option lists into a leading `Add “…”` row.
- **DO** load query-driven filter groups only while the menu is open, and keep every selected ID in the source, including ones outside the visible window.
- **DON'T** run a second substring filter over rows the source already matched, or reorder rows when a checkbox toggles or a page loads.

```tsx
<Dropdown.MultiSelectItem
  label={label}
  checked={selected().includes(label)}
  onChange={(checked) => setSelected((values) => (checked ? [...values, label] : values.filter((v) => v !== label)))}
  onOnly={() => setSelected([label])}
>
  <span class="flex-1 truncate">{label}</span>
</Dropdown.MultiSelectItem>
```

## Listboxes and comboboxes with menu chrome

- **DO** render a listbox or combobox popup `as={Dropdown.ContentFrame}`, with `Dropdown.GroupFrame` and `Dropdown.ItemFrame` for its groups and rows, so it looks like a menu but keeps its own semantics.
- **DON'T** copy the menu's classes onto a custom popup.

## Menus inside a focus boundary

A composer, dialog, or call overlay marks its root with `.portal-scope` so focus stays inside it.

- **DO** pass `portalScope="local"` to `Dropdown.Content` (or `Dropdown.SubContent`) to mount the menu inside the nearest `.portal-scope`.
- **DON'T** let a menu opened from a composer portal to the body, outside the composer's focus boundary.

## Raw Kobalte menus and submenus

A menu that cannot use `Dropdown` (a themed editor menu) still joins the shared stacking and depth.

- **DO** wrap it in `MenuStack` (or build one with `createMenuStack`, both from `@ui/utils/menuStack`), mount its portal at `stack.parentMount()`, set `ref={stack.setElement}` on the content, and wrap the content in `MenuLayer`.
- **DO** import `MenuLayer` from `@ui` and repeat `MenuStack`, `Portal`, and `MenuLayer` for each submenu so it stacks above its parent and steps one depth further.
- **DON'T** patch `z-index` for one caller: z-order comes from the menu stack and is separate from depth.

```tsx
<MenuStack>
  {(stack) => (
    <DropdownMenu.Portal mount={stack.parentMount()}>
      <MenuLayer depth={props.depth}>
        <DropdownMenu.Content<'div'> ref={stack.setElement} class="menu-surface z-modal min-w-52 p-1">
          {/* items; submenus repeat MenuStack + Portal + MenuLayer */}
        </DropdownMenu.Content>
      </MenuLayer>
    </DropdownMenu.Portal>
  )}
</MenuStack>
```

Not for depth and surface colors: read [layer depth](layer-depth.md).
