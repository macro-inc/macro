# Composer, editor, or block

Walkthrough for adding or changing an entity composer, a block view, or a
Lexical-backed editor surface. Rules cited live in `.agents/rules/web/`.

## 1. Build a composer from `EntityComposer` slots

- `EntityComposer` (`src/components/ui/components/EntityComposer.tsx`) is the
  layout: `Root`, `Header`, `Expand`, `Close`, `Main`, `Title`, `Body`,
  `Properties`, `Footer`, `Submit`. The host (split, popover, dialog) supplies
  the surface.
- Put feature behavior in a parts object over one context, then compose a
  desktop and a mobile view from the same parts (FE-26,
  [composition](../ui-components.md#composition)).

From `src/features/task-composer/views/desktop-task-composer.tsx`:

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

## 2. Keep block code an adapter (FE-34, FE-47)

- `definition.ts` calls `defineBlock` with `component: lazy(() =>
  import('./<name>-block'))`, a `loading` skeleton, `load`, and its metadata (`name`, `description`,
  `accepted`, …); no behavior.
- `<name>-block.tsx` reads block state once (`useBlockId`, `blockData()`,
  `useCanComment`) and passes props to a feature component that never imports
  `@core/block`.

From `src/features/block-video/video-block.tsx`:

```tsx
// ✅ block state read here only, handed down as props
const documentId = useBlockId();
const canComment = useCanComment();
<MacroVideoReview
  documentId={documentId}
  videoUrl={blockData()?.videoUrl}
  canComment={canComment()}
/>
```

- Never wrap a descendant in `<Block>` to satisfy a dependency; add a feature
  context or prop instead.

## 3. Share a surface between block and view

- A surface that renders in both a block and a view (a Drive detail pane) is a
  provider + parts, not a host view with slot props. `MarkdownDocument` is used
  by `src/features/block-md/component/Block.tsx` and
  `src/features/drive-view/views/MarkdownDetail.tsx`; pattern in
  [architecture](../architecture.md).

## 4. Menus and pills inside the composer

- Use `Dropdown`/`Select` from `@ui` (FE-53); pills open popovers wrapped in
  `MenuLayer` ([layers](../ui-components.md#menus-popovers-and-layers)).
- A composer hosted in a popover split or a dialog passes
  `<EntityComposer.Root depth={1}>` so its menus are depth 2. A host whose
  depth varies by where it opens pins a `Layer` (calendar composer: 3).
- Mount menus in the composer's `.portal-scope` (`Dropdown.Content
  portalScope="local"`, `EventComposerPopoverPortal`) to stay in its focus
  boundary.
- Dialogs started from a composer menu: [dialogs](../ui-components.md#dialogs).

## 5. Editor content and Lexical nodes

- New or changed node: bump the version counter and render at final height
  ([`lexical-nodes.md`](../../../../.agents/rules/web/lexical-nodes.md),
  [how](../ui-components.md#editors-and-lexical-nodes)).
- Moving the caret between title and body focuses the target root first
  (`src/features/block-md/component/title-navigation.ts`).
- Decorator or plugin writes the person did not make use
  `BACKGROUND_UPDATE_TAGS` and only fire on a changed value.

## 6. Mobile

- FE-70 (mobile): the mobile composer is its own view under `views/mobile/`;
  ask how it should behave on phone unless obvious (FE-54) ([mobile](../mobile.md)).
- Swap pickers through the parts' slots rather than branching inside parts.

From `src/features/task-composer/views/mobile/task-composer.tsx`:

```tsx
<TaskComposerParts.Root
  composer={props.composer}
  tagsPill={InlineTagsSheetPill}
  propertyEditor={Property.SheetEditor}
  datesEditor={StartDueSheetEditor}
>
```

- Tapping a pill keeps focus in the title or body so the keyboard stays up
  (`preventDefault` on the button's pointer/mouse down). Sheets, keyboard, and
  focus rules: [`mobile.md` rule](../../../../.agents/rules/web/mobile.md).

## Check

- Desktop composer opens in split, popover, and dialog hosts; menus and
  submenus paint at depth 2 above the composer
  (`src/components/ui/components/Dropdown.test.tsx` covers composer hosts).
- No new `useBlock*`/`@core/block` import outside `<name>-block.tsx`.
- A changed node bumped `version.ts`; reload a channel with the node in an
  older message and confirm the scroll doesn't move.
- Title Enter/ArrowDown lands the caret in the body; background writes don't
  steal focus from another field.
- On a phone: pickers open as sheets, the keyboard stays up after tapping a
  pill, Enter inserts a newline.
- Tests: `bun run test <feature path>` and `bun run test src/components/ui`
  when a primitive changed ([testing](../testing.md)).
