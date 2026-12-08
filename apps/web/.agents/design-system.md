# Design system

Control roles, bars, loading, surfaces, tokens, spacing, selection, and copy.
Details for
[`design-system.md`](../../../.agents/rules/web/design-system.md) and the styling
parts of [`ui.md`](../../../.agents/rules/web/ui.md). Browse components at
`/app/component/ui`; per-surface behavior (top bars, header collapse, More
menus, multiselect dropdowns) is in the browser
[UI conventions](../../../docs/agent-guide/ui-conventions.md).

## Control roles (FE-60)

| Role | Use | Never |
| --- | --- | --- |
| Switch a view, section, or one of a few values | `Tabs` (`wrap` for preset chips in forms) | Buttons, a `ButtonGroup`, or an island acting as tabs |
| Tabs owning panels or a dynamic set (add, rename) | `TabSelector` (`Root`, `List`, `Tab`, `Panel`, `AddMenu`) | `@kobalte/core/tabs` in a feature |
| Related header actions | `HeaderActionGroup` | A hand-built bordered row |
| One on/off toggle, icon-only layout choice | `Button` with `aria-pressed` | A custom active tint |
| Many options, or header tabs that no longer fit | `Tabs iconOnly` first, then `Dropdown` / `Select` (`MobileDrawer` on touch) | Scrolling or wrapping a header tab row |
| Create, search in a collection header | `ViewCreateButton`, `ListHeaderSearch` | One-off New or search buttons |
| Mobile chrome row action | `Button variant="ghost" finish="island"` (FE-75 (design-system)) | Fill or size on `class`; a tab pill as a button |
| Text entry, search | `Input`, `InputGroup`, `SearchBar`, `settings-input` | Raw `<input>` with own border or focus color |
| Several short values, suggested or typed | `ChipCombobox`; message recipients `RecipientSelector` | Comma-separated `Input` |
| Menu, popover, floating toolbar, editor panel | `Dropdown`, `Toolbar`, or `menu-surface` on the overlay root | Own fill, border, shadow; `bg-menu-glass` |
| Dialog | `Dialog`, or `elevated-surface` on a custom dialog root | `bg-dialog`/`bg-surface` with own radius and shadow |
| Card on a page, message, or document | `Card variant="raised"` + `Card.Header`/`Body`/`Footer`; main action `secondary`, rest `ghost` | Default `outlined` Card, `rounded-xl border bg-panel` frame, `primary` inside |
| Card in agent chat or dialog | `Card variant="filled" depth={3}`, `Item` in `Card.Header`; nested block `Card variant="filled" offset={1}` | Hand-built frame, tiles, pills, `primary` inside |
| Content loading, view skeleton | `Skeleton` (`@ui`); `ViewSkeleton` with tabs and `controls` | `animate-pulse` boxes, "Loading…" text, content spinners |
| Action pending | `Button loading`, `Spinner` | Ad-hoc `animate-spin` glyphs |
| Notification | `toast` (`@core/component/Toast/Toast`, [ui components](ui-components.md)) | A second toast service |

Documented exceptions: Fig editor panel tabs and the mobile share sheet's
`UnderlineTabs` (`src/lib/core/component/UnderlineTabs.tsx`).

## Bars and headers

- FE-62 sizes: detail headers `sm`/`icon-sm` and `Tabs size="sm"`; list headers
  (any header with New or Search) `md`/`icon-md`, as is a bar whose tabs are a
  32px `TabSelector` (routine header).
- Detail-header island order: entity actions, sharing, navigation, detail
  toggle. Keep sharing, item navigation, and detail toggles in separate groups.
- A labelled action outside an island (`HeaderActionButton`,
  `ChatWithAgentButton`) is 32px: in a detail header pass `grouped` and put it
  in a `HeaderActionGroup`.
- FE-61: a split button (`ButtonGroup` with a menu trigger) is its own island,
  never nested, including through `SidePanel.HeaderActions`. Use
  `ButtonGroup.Button` segments; ordinary Buttons stay independent.
- Only active filter chips sit below a header (the redesigned Drive view's
  filter and Ask AI row is the exception).
- Register `useViewTabHotkeys` beside the `Tabs`, scoped with
  `splitRootScope(panel)`; sidebar navigation and the rest of a view never bind
  Tab. Tabs atop a list that is the sidebar (Chat) are that pane's top bar.
- FE-63: size icon actions with an explicit `icon-*` size and put glyph size on
  the rendered icon; Button does not size descendant SVGs.
- FE-64: a toggle whose label and icon flip with its state (Mute/Unmute) omits
  `aria-pressed` and keeps one fill.
- FE-75 (design-system): the island finish is 40px, square for `icon-*` sizes,
  padded for a labelled one (a filter count); sidebar toggle, filters, search,
  clear, Calendar's Today.
- Header collapse and insets: [Top bars](../../../docs/agent-guide/ui-conventions.md#top-bars).

From `src/features/channel/Channel/ChannelDetail.tsx` (detail header):

```tsx
// ✅ tabs on the left at sm; actions in islands on the right, 8px apart
<Tabs aria-label="Channel sections" size="sm" touch="inset"
  options={isCollapsed() ? withChannelTabIcons(tabs()) : tabs()}
  iconOnly={isCollapsed()} value={activeTab()} onChange={setActiveTab} />
// …
<div class="header-actions group/header-labels ml-auto flex shrink-0 items-center gap-2 touch:gap-1">
  <HeaderActionGroup label={t('teammateSidebar.panes')}>
    <TeammateSidebarToggle grouped />
  </HeaderActionGroup>
</div>
```

## Button variant policy

- `primary` (the default) is solid neutral: main create, save, submit, invite,
  approve, continue. Keep existing primary consumers, selected-state controls
  included. `accent` only for intended theme-color emphasis.
- Quiet Back, Close, Cancel, and unframed inline utilities pass explicit
  `variant="ghost"`; omitting the variant means primary.
- Send in Home/AI chat, channels, and email is the shared flat `SendButton`.
  `ViewCreateButton` stays `variant="secondary" finish="raised"`.
- Filled variants and `ButtonGroup` frames are raised on desktop and glass on
  touch automatically; `finish="flat"` opts out, `finish="raised"` frames a
  ghost or link action. Outline, bare, and grouped segments stay flat.
- App Buttons use `secondary`, not `outline` (the API stays for the gallery).
  Never recolor Button descendants from `SettingsPage`.
- Exception: selected `ReactionChip` uses `appearance="bare"` with accent-tint
  classes; unselected reactions stay `secondary`.
- Property side-panel row actions: 24px ghost Buttons, 16px glyphs, remove is
  `danger-ghost`. Order remove, add, pin at the right edge, pins in one column
  (empty slot when absent); remove reveals on hover/focus, always on touch.

## Loading states (FE-68)

- Content (views, panes, lists, previews, menu bodies, chips, paginated tails)
  uses `Skeleton` composed to the loaded layout at the same height.
- `Skeleton.Root` is the one live region (required `label`, `role="status"`).
  It stays invisible for 150 ms (`delay`; `0` only for route frames with real
  chrome) and appears at once when it replaces another shown Root.
- Atoms (`Line`, `Text`, `Circle`, `Box`) render only inside a Root; presets
  (`Row`, `List`, `Pane`, `Table`, `Board`, `DocPage`, `Chip`, …) open their
  own Root when given a `label`. Otherwise compose atoms in a local
  `*-skeleton.tsx`, with no fill or animation of its own.
- Wrap the content that changes, never chrome; `fallback={null}` only for
  invisible backstops; nested boundaries never re-skeleton drawn areas.
- A view skeleton is `ViewSkeleton` with the view's title, tabs, and `controls`
  (`src/features/reviews-view/reviews-view-skeleton.tsx`).
- Action states only: `Button loading`/`Spinner` (verb labels like "Saving…"
  only on that button), `TextShimmer`/`WorkingLine` for AI streaming,
  determinate progress for uploads/imports, pull-to-refresh.
- An exception to `tsx-suspense-needs-fallback`, `tsx-no-loading-text`,
  `tsx-no-content-spinner`, `tsx-skeleton-shimmer`, or
  `tsx-animate-spin-only-in-spinner` goes in the rule's `ignores` with a reason.

From `src/features/time-tracking/tasks-time.tsx`:

```tsx
// ✅ preset at the loaded shape, translated label
<Suspense fallback={<Skeleton.List label={t('common.loading')} variant="entity" />}>
// ❌ <Suspense fallback={<div class="animate-pulse h-40" />}>
```

## Surfaces

- FE-67: on a `Surface` or `Panel` pass `hideBorder`, keep `rounded-xl
  bg-surface`. Edge-reaching child fills cover the dark bevel (exceptions:
  reply composer, mobile drawer, call controls, fullscreen media).
- Menu depth, `Layer`, and submenu stacking:
  [ui components](ui-components.md#menus-popovers-and-layers).
- Dropdown and context menus reuse the same styled items and padded groups;
  vary only root, trigger, and content composition.
- FE-66: filter chips are pills with the `edge-button` border, control fill,
  and `overlay-*` hovers.
- Side panel widths and overlay behavior: [mobile](mobile.md).

## Tokens and theming

- FE-25: use semantic tokens (`text-failure-ink`, `bg-selected`, `text-ink-muted`).

From `src/features/task-templates/views/shared/task-template-controls.tsx`:

```tsx
// ✅ semantic token; siblings spaced by the parent's gap (FE-74)
<div class="flex flex-col gap-2">
  <p>{t('create.taskTemplateDeleteBody')}</p>
  <p role="alert" class="text-sm text-failure-ink">…</p>
</div>
// ❌ <p class="mt-2 text-red-500"> — palette class renders nothing; child margin spaces siblings
```

- FE-72: shift lightness in OKLab. From `src/index.css`:

```css
/* ✅ */
--color-panel: oklab(from var(--theme-panel, var(--color-surface-1)) calc(l - 0.025) a b);
/* ❌ oklch(from … calc(l - 0.025) c h): near-neutral hue drops to 0deg (pink) */
```

- Theme tokens: one `:root, [data-theme-light]` block of dark defaults, then
  one `[data-theme-light='true']` override, both in `src/index.css`; narrower
  conditions nest inside. `@theme` only registers Tailwind tokens. Never add
  separate border, Button, glass, or avatar theme blocks. Runtime themes apply
  through the registry in `src/features/theme/`.
- FE-30/FE-32: shared styling is a component with variant props, never an
  exported string (`const DAY_CELL_CLASS = '…'`) or a one-off `@utility`.

## Layout and spacing (FE-74)

- Related elements share one container; the container's `gap` and padding space
  them (see the example above). Margin only places a component against its
  surroundings (`ml-auto` on the header actions row above).

## Selection

- Chosen or checked: tinted fill plus accent ring
  (`bg-selected ring-1 ring-inset ring-accent`, see
  `src/features/channels-view/components/rail/ChannelOption.tsx`); `Checkbox`
  and `RadioGroup` fill with `data-checked:bg-accent`.
- Keyboard-highlighted command palette row: neutral `bg-active`
  (`CommandMenuPrimitives.tsx`). Dropdown and Select rows highlight with
  `data-highlighted:bg-ink/5`.
- Multi-select options are checkbox rows (`Dropdown.MultiSelectItem`), not
  active pills; independent settings stay `Dropdown.CheckboxItem`
  ([pattern](../../../docs/agent-guide/ui-conventions.md#multiselect-dropdowns)).
- No colored left border on a rounded container to mark selection.
- Tokens in `src/index.css`: `--color-selected`, `--color-active`,
  `--color-list-highlighted`, `--color-list-selected-highlighted`.
- Mobile chrome and drawers mark selection in ink, never accent (mobile rule).

## Tabs

- In-page tabs use the grouped pill frame (`Tabs` default `variant="grouped"`),
  not underlines. FE-64: flat track, inset selected pill, no raised edges or
  shadows.
- The Agents composer's Auto/Chat/Code switch uses the grouped pill on desktop
  and in the phone drawer; Home keeps its `variant="track"` tabs.
- FE-65: set `touch` to the look the surface had on touch (`pill`, `inset`,
  `segmented`, `pills`, `grouped`).

## Avatars

- Use `Avatar` (`@ui`): its root fills `bg-ink-extra-muted` until an image
  loads; `highlightEdge` draws the `avatar-edge` outline. Never add `ring-*`
  (AvatarGroup's separator owns it) or hand-roll a circular image.

## UI copy

- No explanatory sentences. Show text only when the user wrote it or must see
  it: errors, counts, names.
- Translate every string ([i18n](i18n.md)).

## Copy actions and menu icons

- A copy item in a menu or action sheet (`Dropdown.CopyItem`, `CopyMenuItem`,
  `copyFromMenu`) copies and closes with no check and no toast; only a row whose
  status the user needs stays open.
- A copy control that stays on screen (`CopyButton`, or `createCopyState` with
  `CopyFeedback`) turns its icon into a green check, never a toast. Set
  `CopyButton.copiedTooltip` only when the tooltip must show success text.
- Toast "Link copied to clipboard" only for a keyboard shortcut or command-menu
  copy. Copy helpers report failures and resolve to whether they copied.
- More-menu actions take one shared glyph per action across header, context,
  and mobile menus ([canonical icons](../src/components/icon/system/README.md#menu-action-icons));
  simple choice lists (mute durations) stay text-only.
