# Design system reference

On-demand detail for the path-scoped rules
[`design-system.md`](../../../.agents/rules/web/design-system.md),
[`ui.md`](../../../.agents/rules/web/ui.md), and
[`ui-primitives.md`](../../../.agents/rules/web/ui-primitives.md). The rules hold
the invariants; this page holds the role table, per-component policy, and
documented exceptions. Browse the components at `/app/component/ui`
(Foundations → Controls).

## Control roles (FE-60)

| Role | Use | Never |
| --- | --- | --- |
| Switch a view, section, or one of a few values (`wrap` for separate preset chips in forms) | `Tabs` (desktop pill within a pill) | Buttons, a ButtonGroup, or an island acting as tabs |
| Tabs that own panels or a dynamic collection (tables, form pages, rename, add) | `TabSelector` (`Root`, `List`, `Tab`, `Panel`, `AddMenu`) | `@kobalte/core/tabs` in a feature |
| Related header actions (filters, view options, sharing, navigation) | `HeaderActionGroup` | A hand-built bordered row |
| One on/off toggle, or an icon-only layout choice | `Button` with `aria-pressed` | A custom active tint |
| Many options, or header tabs that no longer fit | `Dropdown` / `Select`, `MobileDrawer` on touch, or `Tabs iconOnly` first | Scrolling or wrapping a header tab row |
| Create, search in a collection header | `ViewCreateButton`, `ListHeaderSearch` | One-off New or search buttons |
| An action in a mobile chrome row (sidebar toggle, filters, search, clear) | `Button variant="ghost" finish="island"` | `island`, a fill or a size on the Button's `class`, or a tab pill used as a button |
| Text entry, search fields | `Input`, `InputGroup`, `SearchBar`, `settings-input` | A raw `<input>` with its own border, radius, or focus color |
| Several short values picked from suggestions or typed (domains, people and companies) | `ChipCombobox`; message recipients use `RecipientSelector` | A comma-separated text `Input` |
| An anchored panel of form controls (tabs, selects, switches) opened from a button | `Popover` (`Trigger`, `Content`, `Section`, `Title`); extend it when it lacks a part | Form controls in a `Dropdown`, or `@kobalte/core/popover` with a hand-built panel in new code |
| Menu, floating toolbar, editor panel, or a popover that is not a form panel | `Dropdown`, `Toolbar`, or `menu-surface` on the overlay root | A hand-built fill, border, and shadow, or `bg-menu-glass` |
| Dialog or modal card | `Dialog`, or `elevated-surface` for a custom dialog root | `bg-dialog`/`bg-surface` with its own radius and shadow |
| A card on a page, in a message, or in a document (routines, template and document cards, agent session cards) | `Card variant="raised"`, the Discover cards' surface, composed of `Card.Header`, `Card.Body`, `Card.Footer`; its main action is `secondary`, the rest `ghost` | The default `outlined` Card, a `rounded-xl border bg-panel` frame, a border or fill of its own, or a `primary` button inside the card |
| A card in an agent chat or dialog (agent tool cards, approvals) | `Card` (`variant="filled" depth={3}`) composed of `Card.Header` with an `Item`, `Card.Body`, `Card.Footer`; a block nested in any card is `Card variant="filled" offset={1}` | A hand-built frame, tiles or pills, or a `primary` button inside the card |
| Content loading, view skeleton | `Skeleton` from `@ui` (`Root`, atoms, presets); `ViewSkeleton` with the view's tabs and `controls` | `animate-pulse` boxes, own fills, "Loading…" text, content spinners |
| Action pending | `Button loading`, `Spinner` | ad-hoc `animate-spin` glyphs |
| Transient notification or persistent notice | `toast` from `@core/component/Toast/Toast` | A second toast service or hand-built global notification overlay |

Documented FE-60 exceptions: the Fig editor's panel tabs and the mobile share
sheet's `UnderlineTabs`.

## Loading states (FE-68)

**Content** is anything rendered in place of data the user is about to read or
act on: views, panes, lists, details, blocks, previews, popover and menu
bodies, chips, side-panel sections, paginated tails. It uses `Skeleton`
composed to the loaded layout, at the same height:

- `Skeleton.Root` is the only live region (`role="status"`, `aria-busy`,
  required `label`). It reserves layout from the first frame, stays invisible
  for 150 ms (`delay`; `0` only for route frames with real chrome), then fades
  in. A Root that mounts while another shown Root is mounted, or within
  100 ms of one unmounting, appears at once, so chained fallbacks never
  blink. Under reduced motion it is a static fill with no fade.
- Each fill sweeps once when mounted, then rests at the base color while
  loading continues.
- Atoms (`Line`, `Text`, `Circle`, `Box`) are `aria-hidden` and must render
  inside a Root (a dev error otherwise). `Line` heights follow the type scale.
- Presets (`Row`, `List`, `Pane`, `Table`, `Board`, `DocPage`, `EditorFrame`,
  `Media`, `Chip`, `Section`, `Breadcrumb`, `CalendarGrid`) open their own
  Root when given a `label`, or join an enclosing one. When none fits, compose
  atoms in a thin local `*-skeleton.tsx`; never add a fill or animation.
- Share the loaded view's layout classes, sizing rules, or wrappers so the
  content keeps its alignment across pane sizes. A few varied lines usually
  convey a document or message body.
- `<Suspense fallback={<Skeleton.X label="…" />}>` around the content that
  changes, never around chrome; `fallback={null}` only for invisible
  backstops. Nested boundaries must not re-skeleton an area already drawn.
- A loading feature flag is not "off": show the skeleton while it resolves.

The lint rules `tsx-suspense-needs-fallback`, `tsx-no-loading-text`,
`tsx-no-content-spinner`, `tsx-skeleton-shimmer` and
`tsx-animate-spin-only-in-spinner` are errors; a file that needs an exception
is listed in the rule's `ignores` with the reason.

**Action** states are the only other loading treatments: `Button loading` /
`Spinner` for pending buttons (verb labels such as "Saving…" only on that
button), `TextShimmer` / `WorkingLine` for AI streaming, determinate progress
for uploads and imports, and sync indicators (pull-to-refresh, the touch tab
loading bar).

Unit tests that `vi.mock('@ui')` and render a skeleton need `Skeleton` in the
mock; prefer not mocking `@ui`.

## Bars and headers

- **FE-61** A split button (`ButtonGroup` with a menu trigger) is its own
  island; never nest it inside another, including through
  `SidePanel.HeaderActions`. Use `ButtonGroup.Button` for explicit segments and
  `variant="secondary" finish="raised"` for action frames; ordinary Buttons
  stay independent.
- **FE-62** Detail-header islands, in order: entity actions, sharing,
  navigation, detail toggle. Detail-header groups use `sm` labelled segments
  and `icon-sm` icon-only segments, and detail-header `Tabs` use `size="sm"`
  (28px controls). List-header groups and Tabs (any header with New or Search)
  use `md` / `icon-md`, matching New and Search; so does a bar whose tabs are a
  32px `TabSelector` (the routine header). A labelled action outside an island
  (`HeaderActionButton`, `ChatWithAgentButton`) is 32px, so in a detail header
  give it `grouped` inside a `HeaderActionGroup`. Only active filter chips sit
  below the header (the redesigned Drive view's dedicated filter and Ask AI row
  is the documented exception). `useViewTabHotkeys` registers beside the tabs
  on the split's own scope (`splitRootScope`, which an inline preview keeps); a
  sidebar's navigation and the rest of a view never bind Tab. Tabs atop a list
  that is the sidebar (Chat) are that pane's top bar.
- **FE-63** Never resize or recolor a control from a wrapper
  (`[&_button]:size-8`); use an explicit `icon-*` size for icon actions. Put
  glyph sizing on the rendered icon, not on Button or ancestor SVG selectors.
- **FE-64** Desktop Tabs share a flat rounded track with an inset selected
  pill; Button uses the semantic pressed fill for its variant. A toggle whose
  label and icon flip with its state (call mic and camera: Mute/Unmute) omits
  `aria-pressed` and keeps one fill. Use the same grouped `Tabs` pill for the
  Agents composer's Auto/Chat/Code switch on desktop and in the phone drawer;
  preserve Home's existing track tabs. Use borders and selected fills, not
  raised edges, gradients, or shadows.
- **FE-75** The chrome island's fill and hairline edge at 40px: square for
  `icon-*` sizes, padded for a labelled one (a filter count). Applies to the
  sidebar toggle, filters, search, clear, and Calendar's Today. A fill or size
  on the Button's `class`, or a tab pill used as an action, is left to review.

## Surfaces

- **FE-67** On a `Surface` or `Panel`, pass `hideBorder` and keep
  `rounded-xl bg-surface` (core utilities outrank `@utility` classes). A child
  fill that reaches the overlay's edge covers the dark-mode bevel
  (`menu-surface`'s inset edges). Documented exceptions: the reply composer,
  mobile drawer, call controls, and fullscreen media viewers.
- Use `MenuLayer` inside a raw menu portal, or `Dropdown.ContentFrame` for
  shared menu chrome. Both advance `Layer offset={1}` from the opener's Solid
  context, which survives portals even though DOM/CSS ancestry does not. Each
  submenu advances again, clamped at depth 4. An explicit `depth` overrides the
  offset; without any enclosing Layer, preserve the normal depth-2 menu fallback.
  The menu's glass and raised controls derive from the resulting surface.
  A host whose depth varies by where it opens pins its own Layer, as the
  calendar composer does (3). `LayerScope` sets the depth nested layers
  inside measure from without the data-depth marker, recolouring nothing:
  composers in a popover split or a dialog pass `EntityComposer.Root
  depth={1}`, so every menu in them is depth 2.
- Use shared `createMenuStack`/`MenuStack` for portaled submenus: inherit the
  parent's portal host outside its painted content and stack above its effective
  z-index, independently of surface depth; never patch z-order per caller.
- **FE-66** Filter chips use the input frame: pill, `edge-button` border, and
  control fill, with `overlay-*` hovers.
- **FE-68** Compose `Skeleton` atoms and presets to the loaded layout (see
  Loading states). A view's skeleton shows its title, view tabs, and header
  controls as placeholders.
- Reuse the same styled items and padded groups for dropdown and context
  menus; vary only their root, trigger, and content composition.

## Button variant policy

- `variant="primary"` is the main create, save, submit, invite, approve, or
  continue action: solid neutral (black with white text in light themes, white
  with black text in dark). Keep existing primary consumers on `primary`,
  including selected-state controls. Use explicit `variant="accent"` only for
  separately intended theme-color emphasis.
- Home/AI chat, channel, and email Send actions use the shared primary
  `SendButton`, which is flat: no raised edge around the circle in either
  theme. Keep the shared New launcher (`ViewCreateButton`) on
  `variant="secondary" finish="raised"`, and retain secondary, outline, ghost,
  and danger variants for their own roles.
- Quiet Back, Close, Cancel, and unframed inline utility actions use explicit
  `variant="ghost"`; omitting the variant opts into solid neutral primary, not
  accent. Keep intentional framed groups and selected-state actions in their
  own variants. Size every rendered glyph explicitly, including children passed
  through action wrappers; Button does not size descendant SVGs.
- Primary, accent, secondary, danger, and success Buttons and ButtonGroup
  frames automatically use the raised desktop finish and shared glass on
  touch. `finish="flat"` opts out; `finish="raised"` frames a ghost/link
  action. Outline variants, bare controls, and grouped segments stay flat.
- Current application Button usages trial `secondary` instead of `outline`,
  including shared wrappers and groups. Keep the outline API and canonical
  Button gallery examples; do not change outline variants on badges, inputs,
  or other components.
- Settings actions that previously used inverse-filled `cta` styling use
  explicit `variant="primary"` (creation, runtime setup, billing, invitation,
  signature save). Keep accent, ghost, and destructive actions in their roles;
  do not recolor Button descendants from `SettingsPage`.
- Selected reaction chips are a deliberate local exception: `ReactionChip`
  uses `appearance="bare"` with accent-tint, accent-text, and overlay classes
  for its soft selected treatment. Keep unselected reactions on `secondary`.
- Property side-panel pin and add-value actions are standard ghost Buttons at
  24px with 16px glyphs and extra-muted resting ink; remove actions use
  `variant="danger-ghost"`. Keep shared hover tokens, not `appearance="bare"`
  or custom surface-hover fills. Pin and add-value stay visible; remove and
  secondary row actions reveal on hover or keyboard focus and stay available
  on touch. Order row actions remove, add, then pin at the right edge; every
  pin lines up in one column, and a row that can't take an action reserves an
  empty slot of the same size. Pinned glyphs use accent ink; suppress only the
  resting pressed fill, keeping the ghost hover token and toggle semantics.
  Keep editor focus restoration on value triggers, not row actions.

## Toasts

- Toasts keep their own `--color-toast` surface, border, and light/dark
  shadows, not `menu-surface`. Status icons are standalone (no badge
  background), anchored to the title's first line. Descriptions, custom
  content, and stacked actions align with the title; callers never add
  surface colors.
- Desktop: inset close buttons 8px from the right (and the top on multiline
  cards) and reserve room so text and actions never collide. Mobile notices
  omit the close icon and swipe left or right. Simple phone notices are
  content-width pills with 24px between title and inline actions, even when
  the action group wraps; rich mobile cards are 92vw clamped to 320–480px,
  never wider than the available width. Keep desktop and mobile sizing
  independent.
- With a description or custom content, actions go below it, even with
  `actionLayout: 'inline'`. Without one, a single action sits beside the
  title; several stack unless `actionLayout: 'inline'`. Keep titles short and
  put names, explanations, and recovery steps in the description. Omit
  trailing periods on short descriptions. Folder creation and upload notices
  keep the success check and use `titleIcon` for a folder glyph beside the
  folder name, with no description and one inline Open action. Embedded
  content keeps stacked actions because it owns its title.
- The app-update prompt keeps its full title, “A new version of Macro is
  ready,” a text-only Reload label, the standard neutral background and
  border, an accent Macro logo and accent Reload button, and a secondary Maybe
  later.
- Optional 16px action icons only where they clarify: `arrow-counter-clockwise`
  for Undo, retry, reload, and reconnect; `arrow-square-out` for Open;
  `square-half` for Open split. View and generic forward actions stay
  text-only. `trailingIcon: true` on Open and Open split; Undo and recovery
  icons sit before their labels. Labelled Dismiss, Not now, and Maybe later
  are text-only; `x` is only for the icon close control and explicit Cancel.
  Android file preparation shows one danger Cancel and no Dismiss.
- Default: primary Buttons plus a secondary Dismiss. `dismissStyle: 'icon'` on
  Undo and navigation notices replaces Dismiss with a desktop close icon (a
  ghost `icon-sm`, matching the `sm` action's 28px, with a compact gap); mobile
  keeps the action and swipe dismissal. With both destinations, secondary Open
  split comes before primary Open. Optional setup prompts set `dismissLabel:
  t('common.notNow')`; recovery and update-ready prompts `dismissLabel:
  t('common.maybeLater')`, except draft-save recovery, which keeps Save as new
  draft as its only action with a desktop close icon. Preserve existing
  suppression behavior. Actionless desktop toasts keep the close icon.
- `showCloseButton: false` hides only the visible control; expiry, Escape,
  swipe, and user-dismiss callbacks are unchanged. Caller-owned dismissal
  effects go in `onUserDismiss`, not duplicate Hide actions. Preserve desktop
  queueing, mobile replacement, and separate persistent regions.
  `ToastContent` is the shared renderer for isolated gallery regions, not an
  alternative application service.
- Setup prompts use an accent leading icon for their subject (`calendar` for
  calendar access, `desktop` for local runtime setup, `tray-arrow-down` for
  history import); setup actions and
  Not now stay text-only. Recovery prompts use danger titles and subject icons:
  `envelope` for inbox-only reconnect and email access, `calendar` with
  “Reconnect email and calendar” for combined reconnect, `plug` for
  integration reconnect; draft-save recovery uses `exclamation-mark` and the
  failure color. Descriptions and non-destructive recovery buttons stay
  neutral; app-update titles stay neutral.
- Loading toasts and custom loading icons use the shared `Spinner` (it owns
  its motion and respects reduced motion); `decorative` when surrounding
  content names the operation. Keep determinate progress bars when progress is
  known.
- Toast gallery previews stay isolated from app notifications: app-position
  examples reuse normal offsets and queueing, and clear their synthetic
  records and timers when switching examples or leaving the page.

## Copy actions and menu icons

- A copy item in a menu or action sheet (`Dropdown.CopyItem`, `CopyMenuItem`,
  `copyFromMenu`) copies and closes the menu with no check and no toast; only a
  row that must show a status the user needs (Clone brain's expiry) stays open.
  A copy control that stays on screen (`CopyButton`, or `createCopyState` with
  `CopyFeedback`) turns its icon into a plain green check, never a success
  toast. Toast "Link copied to clipboard" only for a keyboard shortcut or
  command-menu copy. Copy helpers report failures and resolve to whether they
  copied.
  Set `CopyButton.copiedTooltip` when the tooltip must show temporary success text.
- Top-level More-menu actions take one shared interface icon, the same glyph
  for the same action in header, context, and mobile menus, per the
  [canonical action icons](../src/components/icon/system/README.md#menu-action-icons);
  simple choice lists (mute durations) stay text-only.

## Primitive internals

- Ports from shadcn-solid start from the upstream structure and behavior, then
  reshape exports to the local slot-based compound API, swap upstream palette,
  surface, border, and status classes for semantic tokens (inputs: `bg-input`,
  `border-edge-muted`, `text-ink`, `text-ink-placeholder`), and add a
  `*.docs.tsx` gallery page and focused `*.test.tsx` coverage.
- `InputGroup` also carries shared ButtonGroup framing instead of composition
  props on `Input`; addon clicks keep event bubbling for delegated controls.
- Button sizes are minimum heights; labelled controls grow with their content.
- Button: keep ordinary children in its flex row so trailing carets,
  truncation, and spacing work; only loading actions need the reserved-content
  layer. Composer Send, microphone, and attachment controls use `icon-md`, with
  20px desktop and 24px touch glyphs. Group labels use `aria-label`;
  `CopyButton` joins a group with `as={ButtonGroup.Button}`. The group frame
  owns its material once, without a whole-group hover treatment.
- Button highlights an open popup only when the same trigger has `aria-haspopup`.
  Reset native pointer/touch outlines in shared controls, show keyboard focus with
  canonical focus-visible edge-focus styling, and retain forced-colors indicators.
- Tooltip's assembled and compound APIs share one implementation and clean up
  closed or detached popups; no document-wide mutation observers per trigger.
- Materials live in `src/index.css`; JavaScript only derives accent text
  contrast and the state-mix direction. Reset runtime material assignments at
  theme boundaries so previews resolve their own palette; never persist
  derived Button tokens in authored theme data.
- Selection controls: checked and indeterminate use the accent fill; marks and
  radio indicators share the accent Button's `button-accent-ink` token;
  unchecked faces stay transparent. Sizes: checkbox/radio `sm` 14px, `md`
  (default) 16px, `lg` 20px; `ToggleSwitch` `xs` 28×14px, `sm` (default)
  32×16px, `md` 40×20px. Switch thumbs stay fixed white with a secondary border
  in every state and theme; only the track turns accent (no accent-contrast on
  the thumb). Code-preview controls use the shared `ToggleSwitch`.
- `InlineCheckbox` is only an aria-hidden decoration for a row or control that
  owns selection, focus, and input semantics; entity lists use it inside
  `MultiSelectCheckbox` (shift-click, full-cell hit targets). Single-select
  menus keep their trailing `SingleSelectCheck`. Checkbox draw/retract and
  switch press motion are CSS-only and respect reduced motion. Selection-control
  focus indicators stay independent of Button styling.

## UI conventions detail

- **FE-23** Carets match Discussion, SplitFileMenu, and CollapsibleMessage.
- **FE-26** Push data fetching and mutations up to use-case components. Context
  is scoped to a subtree with a clear owner (`Message.Content` reading a
  `MessageContext`); a composed primitive never needs use-case context (a
  `RecipientsSelector` never requires an `EmailComposeContext`). Prefer
  children or JSX slots over render props when the parent passes no data.
- **FE-30** A class string can't carry structure, props, or behavior: shared
  markup and styling is a component, and styling variants are its props, not
  exported strings (`const DAY_CELL_CLASS = '...'` is the anti-pattern).
- **FE-32** One-off or two-callsite layouts never become `@utility` classes.
- **FE-54** Because a change lands only in the desktop view, a desktop feature
  is absent on mobile until someone adds it to `views/mobile/`.
- Theme tokens: one `:root, [data-theme-light]` block of dark defaults, then
  one `[data-theme-light='true']` override; narrower root or device conditions
  stay inside that area. `@theme` registers Tailwind tokens; component
  utilities and layer or inversion rules keep their own responsibilities. Never
  append separate border, Button, glass, or avatar theme blocks.
- Keep independent checkbox settings on `Dropdown.CheckboxItem`;
  `Dropdown.MultiSelectItem` is for multiselect filter rows.
