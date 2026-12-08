# Layer depth

Read when a surface, menu, or popover paints the wrong background, or when hosting menus inside a composer, dialog, or popover.

## How depth works

Backgrounds come from depth, not a chosen color.
A container declares its depth from 0 (furthest back) to 4 (closest to the viewer), and everything inside reads `bg-surface` (the layer itself) and `bg-inset` (one step back) relative to it, so a component looks right wherever it is nested.

- **DO** set `depth` on the container (`Panel`, `Surface`) and let children use `bg-surface` and `bg-inset`.
- **DO** use `bg-inset` for wells such as inputs and code blocks, and `<Layer offset={1}>` with `bg-surface` to raise an item.
- **DON'T** reference `bg-surface-2` and its siblings in a component: that pins it to one depth.
- **DON'T** nest more than about three depth steps; past that the steps stop reading.
- **DO** check a new component on the Surfaces & Depth gallery page at every depth; contrast that works at only one depth is the most common design-system regression.

## Layer, MenuLayer, LayerScope

All three come from `@ui`.

- `Layer` marks a subtree with `data-depth` 0–4 without rendering a box; `offset` adds to the parent's depth, `depth` is absolute, and the result clamps at 4.
- `MenuLayer` wraps a raw menu or popover's content: one step above the opener's Layer context, which survives portals, or depth 2 when there is no enclosing Layer; an explicit `depth` wins.
- `LayerScope` sets the depth nested layers measure from without adding a `data-depth` marker, so nothing inside recolors.

```tsx
<Panel depth={1}>
  <div class="bg-inset rounded-md p-2">{/* well, one step back */}</div>
  <Layer offset={1}>
    <div class="bg-surface rounded-md p-2">{/* raised item at depth 2 */}</div>
  </Layer>
</Panel>
```

## Menus and popovers

- **DO** rely on `Dropdown.Content`, `Dropdown.SubContent`, and `Dropdown.ContentFrame`: they step through `MenuSurface` already, and each submenu steps once more.
- **DO** wrap a raw Kobalte `Popover.Content` or menu content in `MenuLayer` (FE-67).
- **DON'T** stack z-order by depth: portaled submenus stack through `MenuStack`, which is separate from depth.

## Hosts whose depth varies

A host that opens in different places (a popover from a list, a split panel, a dialog) must not let its menus change color with the opener.

- **DO** pin a `Layer` when the host should also repaint at a fixed depth: the calendar composer wraps its `Popover.Content` in `<Layer depth={3}>`.
- Calendar menus built with `ComposerMenuContent` step one depth further than other menus, on purpose: it wraps `Dropdown.Content` in a `MenuLayer` on top of the menu's own.
- Keep that extra `MenuLayer` in the calendar, and don't copy it into other menus.
- **DO** use `LayerScope` when the host already paints correctly and only its nested menus need a fixed base.
- **DO** pass `depth={1}` to `EntityComposer.Root` when the composer sits in a popover split or a dialog, so its menus land at the standard depth 2; omit it to inherit.

```tsx
<Layer depth={3}>
  {/* menus opened inside escape the card; the editor body owns scrolling */}
  <Popover.Content class="menu-surface …">{/* composer */}</Popover.Content>
</Layer>

<EntityComposer.Root depth={1}>
  {/* fields whose menus open at depth 2 without recoloring the composer */}
</EntityComposer.Root>
```
