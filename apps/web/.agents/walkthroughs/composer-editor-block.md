# Composer, editor, or block

Read when adding or changing an entity composer, a block view, or a Lexical-backed editor surface.

## 1. Build the composer from `EntityComposer` slots

- Use `EntityComposer` from `@ui` for the layout (`Root`, `Header`, `Expand`, `Close`, `Main`, `Title`, `Body`, `Properties`, `Footer`, `Submit`); the host (split, popover, dialog) supplies the surface: [composers](../ui-components/composers.md).
- Put feature behavior in a parts object over one context, and compose a desktop and a mobile view from the same parts (FE-26): [compound components](../architecture/compound-components.md).

```tsx
<TaskComposerParts.Root composer={props.composer}>
  <EntityComposer.Header>
    <TaskComposerParts.ClearDraft />
    <TaskComposerParts.ContinueInSplit />
    <TaskComposerParts.Close />
  </EntityComposer.Header>
  <EntityComposer.Main inert={props.composer.isSavingTemplate()}>
    <TaskComposerParts.Title />
    <TaskComposerParts.Body />
    <TaskComposerParts.Properties />
  </EntityComposer.Main>
  {/* … */}
</TaskComposerParts.Root>
```

## 2. Keep block code an adapter

- Make `definition.ts` only register and lazy-load the block: `defineBlock` with `component: lazy(() => import('./<name>-block'))`, a `loading` skeleton, `load`, and metadata, but no behavior (FE-47).
- Make `<name>-block.tsx` read block state once and pass it as props to a feature component that never imports `@core/block` (FE-34).
- Never wrap a descendant in `<Block>` to satisfy a dependency; add a feature context or prop instead: [legacy blocks](../architecture/legacy-blocks.md).

## 3. Share a surface between a block and a view

- Build a surface that renders in both a block and a view (a Drive detail pane) as a provider plus parts, not a host view with slot props: [compound components](../architecture/compound-components.md).

## 4. Add menus and pills

- Use `Dropdown` and `Select` from `@ui` (FE-53), and wrap the popovers pills open in `MenuLayer`: [menus](../ui-components/menus.md), [popovers](../ui-components/popovers.md).
- Pass `<EntityComposer.Root depth={1}>` for a composer hosted in a popover split or a dialog, so its menus paint at depth 2; a host whose depth varies by where it opens pins a `Layer` (the calendar composer pins 3): [layer depth](../ui-components/layer-depth.md).
- Mount menus in the composer's `.portal-scope` (`Dropdown.Content portalScope="local"`) so they stay inside its focus boundary: [layer depth](../ui-components/layer-depth.md).
- Open dialogs from a composer menu as the dialog rules say: [dialogs](../ui-components/dialogs.md).

## 5. Change editor content and Lexical nodes

- For a new or changed node, raise the markdown version counter and render the node at its final height from the first paint: [composers](../ui-components/composers.md).
- When moving the caret between title and body, focus the target root first.
- Tag decorator or plugin writes the person did not make with `BACKGROUND_UPDATE_TAGS`, and write only when the value changed.

## 6. Build the mobile composer

- Make the mobile composer its own view under `views/mobile/` (FE-70 (mobile)), and ask how it should behave on phones unless that is obvious (FE-54): [mobile](../mobile/overview.md).
- Swap pickers through the parts' slots rather than branching inside parts.
- Keep focus in the title or body when a pill is tapped, so the keyboard stays up (`preventDefault` on the button's pointer and mouse down): [keyboard and focus](../mobile/keyboard-and-focus.md).
- Open pickers as sheets: [sheets](../mobile/sheets.md).

```tsx
<TaskComposerParts.Root
  composer={props.composer}
  tagsPill={InlineTagsSheetPill}
  propertyEditor={Property.SheetEditor}
  datesEditor={StartDueSheetEditor}
>
```

## Check

- [ ] The desktop composer opens in split, popover, and dialog hosts, and its menus and submenus paint at depth 2 above it.
- [ ] No new `useBlock*` or `@core/block` import outside `<name>-block.tsx`.
- [ ] A changed node raised the version counter; reloading a channel with the node in an older message doesn't move the scroll position.
- [ ] Enter or ArrowDown in the title lands the caret in the body; background writes don't steal focus from another field.
- [ ] On a phone, pickers open as sheets, the keyboard stays up after tapping a pill, and Enter inserts a newline.
- [ ] `bun run test <feature path>` passes, plus `bun run test src/components/ui` (its `Dropdown` tests cover composer hosts) when a primitive changed: [testing](../testing/overview.md).
