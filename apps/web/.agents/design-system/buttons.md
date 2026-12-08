# Buttons

Read when adding or changing a Button, an icon action, a toggle, a split button, or a ButtonGroup.

## Variants

- **DO** make main actions `variant="primary"`, the default: solid neutral (black in light themes, white in dark) for create, save, submit, invite, approve, continue, and existing selected-state controls.
- **DO** give quiet Back, Close, Cancel, and inline utilities an explicit `variant="ghost"`; omitting the variant means primary.
- **DO** use `accent` only for intended theme emphasis, never just because an action is primary.
- **DO** use `secondary` for softer neutral actions; app Buttons use `secondary`, not `outline` (the `outline` API stays for the gallery).
- **DO** use `danger` for destructive confirmations and `danger-ghost` for quiet remove actions.
- **DO** use `SendButton` for Send in AI chat, channels, and email; it is flat and shared.
- **DO** keep `ViewCreateButton` at `variant="secondary" finish="raised"`.
- **DON'T** recolor Button descendants from a page wrapper such as `SettingsPage`.
- A selected `ReactionChip` is the one exception: `appearance="bare"` with accent-tint classes; unselected reactions stay `secondary`.

## Finish

- Filled variants (primary, accent, secondary, danger, success) and `ButtonGroup` frames are raised on desktop and glass on touch automatically.
- **DO** pass `finish="flat"` to opt out, and `finish="raised"` to frame a ghost or link action.
- Outline, bare, and grouped segments always stay flat.
- **DO** use `finish="island"` only for a single mobile chrome action (FE-75 (design-system)); `ButtonGroup` takes no island finish.

## Sizes

- Labelled sizes `xs`, `sm`, `md`, `lg`, `xl` and square `icon-xs` to `icon-xl` have minimum heights of 24, 28, 32, 40, and 48px; labelled Buttons grow with their content.
- Touch keeps a 36px minimum hit target.
- **DO** size an icon action with an explicit `icon-*` size and put the glyph size on the rendered icon (`class="size-4"`); Button does not size descendant SVGs (FE-63).
- **DO** use `icon-md` for a composer's Send, microphone, and attach actions.
- **DON'T** resize a Button through `class`.

## Content and states

- **DO** pass plain children: they stay in the flex row, so carets, truncation, and gap work; only `loading` wraps them in a hidden layer under a `Spinner`.
- **DO** show a pending action with `loading`, and use a verb label such as "Saving…" only on that Button.
- **DO** name every icon-only action with `aria-label`, and give it a `tooltip`: a string or `{ content, placement, disabled, hotkey, shortcut }`.
- **DO** use Buttons for actions and anchors for navigation; `variant="link"` is only a look.
- **DO** use `aria-pressed` only for a real on/off toggle, and `aria-expanded` for disclosure, never for selection (FE-64).
- **DON'T** add `aria-pressed` to a toggle whose label and icon flip with its state (Mute and Unmute); it keeps one fill.
- **DO** add `aria-haspopup` on the trigger itself when it opens a menu or dialog: popup-open styling appears only then.
- **DO** keep native disabled behavior and the polymorphic activation guards.
- **DO** keep focus outlines keyboard-only: pointer and touch focus show none, keyboard focus uses the focus-visible edge, and forced-colors indicators stay visible.
- **DON'T** look for `label`, root `hotkey` or `shortcut`, `square`, `depth`, `glass`, or `noTouchResize` on Button; it has none of them.
- **DON'T** spread props containing `children` into a Button style helper: it evaluates Solid getters and can detach memoized content; pass only styling fields.

## Groups

- **DO** build groups from explicit `ButtonGroup.Button` segments, which inherit size and variant from the group, stay flat, and own their interaction states.
- **DO** name a group with `aria-label`.
- **DO** join a group with another control through `as={ButtonGroup.Button}` (for example `CopyButton` or `Dropdown.Trigger`).
- **DON'T** expect a standalone Button to inherit anything from a nearby group.
- The group frame paints its material once and has no whole-group hover.
- **DO** keep a split button (a group with a menu trigger) as its own island, never nested in another island (FE-61).

```tsx
<ButtonGroup variant="secondary" size="sm" aria-label={t('slides.addSlide')}>
  <ButtonGroup.Button class="gap-1.5" onClick={() => addSlide()}>
    <PlusIcon class="size-4" />
    {t('slides.addSlide')}
  </ButtonGroup.Button>
  <ButtonGroup.Divider />
  <Dropdown placement="bottom-start">
    <Dropdown.Trigger as={ButtonGroup.Button} size="icon-sm" aria-label={t('slides.layouts')} tooltip={t('slides.layouts')}>
      <CaretDownIcon class="size-3.5" />
    </Dropdown.Trigger>
    <Dropdown.Content class="min-w-44">{/* layouts */}</Dropdown.Content>
  </Dropdown>
</ButtonGroup>
```

## Property side-panel row actions

- **DO** use 24px ghost Buttons with 16px glyphs; remove is `danger-ghost`.
- **DO** order remove, add, then pin at the right edge, with pins in one column (an empty slot when absent).
- **DO** reveal remove on hover and focus, and always show it on touch.
