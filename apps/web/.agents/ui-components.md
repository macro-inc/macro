# UI components

How to compose and extend `@ui` components, menus, dialogs, toasts, and
Lexical nodes. Details for [`ui.md`](../../../.agents/rules/web/ui.md),
[`ui-primitives.md`](../../../.agents/rules/web/ui-primitives.md), and
[`lexical-nodes.md`](../../../.agents/rules/web/lexical-nodes.md). Control
roles, surfaces, and Button variant policy: [design system](design-system.md).

## Composition

- FE-26: fetch and mutate in the use-case component; the parts it renders take
  values and callbacks.
- Scope a context to a subtree with one owner (`Message.Content` reads
  `useMessage()`, i.e. `MessageContext`).
- A composed primitive never needs a use-case context. The compose view reads
  `useCompose()` and hands plain props to a recipient input that works without
  a compose session.
- Pass children or JSX slots, not render props, when the parent passes no data.
- Surfaces shared by a block and a view use provider + parts; one context per
  compound component ([architecture](architecture.md)).
- FE-54: a desktop feature is absent on mobile until added to `views/mobile/`.
  Share parts so both views compose them ([mobile](mobile.md)).

From `src/features/email-compose/views/compose-recipients.tsx`:

```tsx
// ✅ the use-case view owns the context; ComposeRecipientInput wraps
// RecipientSelector and takes props only
const ctx = useCompose();
const recipientSelector = (field: RecipientFieldId) => (
  <ComposeRecipientInput
    options={ctx.recipientOptions}
    selectedOptions={ctx.recipients()[field]}
    setSelectedOptions={(next) => ctx.setRecipients(field, next)}
  />
);
```

## Primitives

- Port from shadcn-solid by keeping upstream structure and behavior, then
  reshape exports into `Object.assign(Root, { Part })` and swap palette,
  surface, border, and status classes for semantic tokens (inputs: `bg-input`,
  `border-edge-muted`, `text-ink`, `text-ink-placeholder`).
- Gallery page: a co-located `*.docs.tsx` exporting `defineDoc({ name,
  category, exports, import, demos })`; wrap each demo in
  `// #region demo:<id>` so the gallery shows its real source
  (`/app/component/ui`).
- `InputGroup` holds one `InputGroup.Input` plus `Addon`, `Button`, and
  `ClearButton`; `align` (`inline-start` default, `inline-end`) places an addon
  regardless of DOM order. Nest it in `ButtonGroup` to share a frame with
  Buttons; addon clicks keep bubbling for delegated controls.

From `src/features/channel/CreateChannelModal.tsx`:

```tsx
<InputGroup size="xl">
  <InputGroup.Addon>
    <HashIcon aria-hidden="true" class="size-4" />
  </InputGroup.Addon>
  <InputGroup.Input id="new-channel-name" value={name()} /* … */ />
  <InputGroup.Addon align="inline-end">
    <span class="text-xs tabular-nums text-ink-extra-muted">{80 - name().length}</span>
  </InputGroup.Addon>
</InputGroup>
```

- Button sizes are minimum heights; labelled Buttons grow with content. Plain
  children stay in the flex row (carets, truncation, gap); only `loading`
  wraps them in a hidden layer under a `Spinner`.
- Composer Send, microphone, and attach use `icon-md` (`SendButton`,
  `MicrophoneAction`). Name groups with `aria-label`; join a group with
  `as={ButtonGroup.Button}` (e.g. `CopyButton`). The group frame paints its
  material once, with no whole-group hover.
- A Button shows popup-open styling only with `aria-haspopup` on the same
  trigger. Reset pointer/touch outlines; keyboard focus uses focus-visible edge
  styling; keep forced-colors indicators.
- Materials live in `src/index.css` (JS derives only accent text contrast and
  state-mix direction); reset them at theme boundaries, never persist derived
  Button tokens in theme data.
- Selection controls: checked and indeterminate fill accent; marks and radio
  dots use `button-accent-ink`; unchecked faces are transparent. Checkbox and
  radio `sm`/`md` (default)/`lg` are 14/16/20px. `ToggleSwitch` `xs` 28×14,
  `compact` 28×16, `sm` (default) 32×16, `md` 40×20, `lg` 40×24; the thumb
  stays white with a secondary border, only the track turns accent.
- `InlineCheckbox` is aria-hidden decoration for a row that owns selection
  (entity lists: inside `MultiSelectCheckbox`); single-select menus use a
  trailing `SingleSelectCheck`. Check and switch motion is CSS-only and
  respects reduced motion.
- `Tooltip` and `Tooltip.Root`/`Trigger`/`Content` share one implementation;
  closed or detached popups clean up, with no per-trigger document observers.

## Menus, popovers, and layers

- `Layer` (`src/components/ui/components/Layer.tsx`) sets `data-depth` 0–4;
  `offset` adds to the parent's depth, `depth` is absolute, results clamp at 4.
- `MenuLayer` wraps a raw menu portal's content: one step above the opener's
  Solid Layer context (which survives portals), depth 2 with no enclosing
  Layer, and an explicit `depth` wins. `Dropdown.Content`/`SubContent` and
  `Dropdown.ContentFrame` (menu chrome for listboxes and comboboxes, via
  `as={Dropdown.ContentFrame}`) get this through `MenuSurface`; each submenu
  steps again.
- A host whose depth varies by where it opens pins a `Layer`: the calendar
  composer wraps its `Popover.Content` in `<Layer depth={3}>`
  (`CalendarComposerSurface.tsx`).
- `LayerScope` sets the depth nested layers measure from without a
  `data-depth` marker, so nothing recolours. Composers in a popover split or a
  dialog pass `<EntityComposer.Root depth={1}>`, so their menus are depth 2.
- Portaled submenus use `createMenuStack`/`MenuStack`: mount under the
  parent's portal host and stack above its z-index, separate from depth. Never
  patch z-order per caller.
- Mount menus inside a composer's `.portal-scope` (`Dropdown.Content
  portalScope="local"`, or `EventComposerPopoverPortal` for popovers) to stay
  in its focus boundary.

From `src/features/block-fig/components/editor-menu.tsx`:

```tsx
<MenuStack>
  {(stack) => (
    <DropdownMenu.Portal mount={stack.parentMount()}>
      <MenuLayer depth={props.depth}>
        <DropdownMenu.Content<'div'> ref={stack.setElement} class="menu-surface …">
          {/* submenus repeat MenuStack + Portal + MenuLayer */}
        </DropdownMenu.Content>
      </MenuLayer>
    </DropdownMenu.Portal>
  )}
</MenuStack>
```

## Dialogs

- FE-28: put the autofocus target first in tab order (a name dialog's
  `Input` before its buttons; `ChannelLabelNameDialog.tsx`). An override
  states its need in a comment.

From `src/features/channel/Call/components/RecordingConsentNotice.tsx`:

```tsx
onOpenAutoFocus={(event) => {
  // Space held for push-to-talk must never answer the notice.
  event.preventDefault();
  if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus();
}}
```

- Menus and commands open dialogs with `openDialog(Component, props, { key,
  owner })` or `useImperativeDialog`; the component takes `ManagedDialogProps`
  and owns its `<Dialog>`; `owner` closes it with the caller.
- Wrap imperative dialogs in their own `<Suspense>` (and `ErrorBoundary` for a
  lazy chunk): `ImperativeDialogHost` sits above the app shell, and its
  per-entry `<Suspense fallback={null}>` renders nothing while loading.

From `src/features/projects/project-entity-actions.tsx`:

```tsx
<ErrorBoundary fallback={/* toast.failure, then close */}>
  <Suspense fallback={null}>
    <ProjectEntityActionDialog {...props} />
  </Suspense>
</ErrorBoundary>
```

## Toasts

- `toast` from `@core/component/Toast/Toast`: `success`, `failure`, `alert`,
  `loading`, `promise`, `custom`, `embed`, `dismiss`. When to use
  `toast.success`: [ui rule](../../../.agents/rules/web/ui.md).
- Options: `subtext` (description), `titleIcon`, `actions`
  (`{ label, icon, trailingIcon, variant, onClick, keepFocus }`),
  `actionLayout`, `dismissStyle`, `showCloseButton`, `persistent`, `replace`
  (update one process's toast in place), `duration`, `hideOnMobile`.
  `toast.custom(config, options)` adds `icon`, `color`, `titleColor`,
  `content`, `dismissLabel`, and `onUserDismiss`.
- `persistent: true` holds a toast until dismissed (mobile: until the next
  notice); pair it with `onCleanup(() => toast.dismiss(id))`.
- Callers add no surface colors (toasts own `--color-toast`). Desktop and
  mobile sizing stay independent; mobile notices swipe away, no close icon.
- With a description or `content`, actions sit below it even with
  `actionLayout: 'inline'`; without one, one action is inline and several stack.
  Short titles; names and recovery steps go in the description, no trailing
  period. Folder create/upload: success check, `titleIcon` folder glyph, one
  inline Open.
- Default dismissal is a secondary Dismiss. `dismissStyle: 'icon'` (Undo,
  navigation) uses a desktop close icon instead. Setup prompts
  `dismissLabel: t('common.notNow')`; recovery and update prompts
  `t('common.maybeLater')`. Actionless desktop toasts keep the close icon.
- `showCloseButton: false` hides only the control; Escape, swipe, and expiry
  still dismiss. Caller dismissal effects go in `onUserDismiss`, not a Hide
  action.
- Action icons only where they clarify: `arrow-counter-clockwise` (Undo,
  retry, reload, reconnect) before the label; `arrow-square-out` (Open) and
  `square-half` (Open split, secondary, before Open) with `trailingIcon: true`.
  Dismiss, Not now, Maybe later, and View are text-only; `x` only on the close
  icon and Cancel.
- Setup prompts: accent subject icon (`calendar`, `tray-arrow-down`).
  Recovery prompts: danger title with `envelope`, `calendar`, or `plug`;
  draft-save recovery uses `exclamation-mark`. Descriptions stay neutral.
- Loading icons use `Spinner` (`decorative` when text names the operation);
  keep determinate progress bars when progress is known. `ToastContent` is
  only for isolated gallery regions.

From `src/features/channel/Call/FullScreenCallPrompt.tsx`:

```tsx
const toastId = toast.custom(
  {
    title: 'Lock-screen calls',
    dismissLabel: t('common.notNow'),
    icon: PhoneIncoming,
    color: 'var(--color-accent)',
    content: () => <div class="text-xs text-ink-extra-muted">…</div>,
    actions: [{ label: 'Allow', onClick: /* … */ }],
  },
  { persistent: true, onUserDismiss: () => props.onHide() }
);
onCleanup(() => toast.dismiss(toastId));
```

## Editors and Lexical nodes

Rule text: [`lexical-nodes.md`](../../../.agents/rules/web/lexical-nodes.md).

- Version bump: raise `MARKDOWN_VERSION_COUNTER` in
  `src/lib/core/component/LexicalMarkdown/version.ts` and add a
  `Version N - <Mon YYYY>. <change>` line (major: new node; minor: field change).
- Media decorators render `MediaLoadingPlaceholder` (`kind`, `label`; fixed
  `aspect-video`) until dimensions are known (`MarkdownVideo.tsx`).
- Heavy decorators use `LazyDecorator`; its `placeholder` must match the
  rendered height (`DatabaseQuery.tsx`).
- Self-initiated writes are tagged and change-guarded.

From `src/lib/core/component/LexicalMarkdown/component/decorator/BookingLinkMention.tsx`:

```tsx
const labelChanged = !!nextLabel && nextLabel !== props.label;
if (!editor || !labelChanged) return; // ✅ write only on change
editor.update(() => { /* node.setLabel(nextLabel) */ }, {
  tag: BACKGROUND_UPDATE_TAGS,
  discrete: true,
});
```

- Moving the caret between fields focuses the target root first.

From `src/features/block-md/component/title-navigation.ts`:

```ts
// ✅ focus the body, then select in it
documentEditor.getRootElement()?.focus({ preventScroll: true });
documentEditor.update($selectDocumentStart);
```

- Container clicks use `focusEditorFromClick(editor)`: it skips
  `editor.focus()` when focus is already inside.
