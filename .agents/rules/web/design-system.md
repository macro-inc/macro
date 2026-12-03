---
description: "Controls come from one component per role, at one height per bar, with one selected state, styled only by their own props; overlays share two surfaces."
paths:
  - "apps/web/src/**/*.tsx"
globs: "apps/web/src/**/*.tsx"
alwaysApply: false
---

# Compose controls from the design system

The app looks inconsistent when a surface invents its own switcher, frames
tabs as actions, or resizes a control from the outside. Like Linear, every bar
uses the same few controls in the same places, so a new surface looks right by
construction. Browse them at `/app/component/ui` (Foundations → Controls).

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
| Menu, popover, floating toolbar or editor panel | `Dropdown`, `Toolbar`, or `menu-surface` on the overlay root | A hand-built fill, border, and shadow, or `bg-menu-glass` |
| Dialog or modal card | `Dialog`, or `elevated-surface` for a custom dialog root | `bg-dialog`/`bg-surface` with its own radius and shadow |
| A card on a page, in a message, or in a document (routines, template and document cards, agent session cards) | `Card variant="raised"`, the Discover cards' surface, composed of `Card.Header`, `Card.Body`, `Card.Footer`; its main action is `secondary`, the rest `ghost` | The default `outlined` Card, a `rounded-xl border bg-panel` frame, a border or fill of its own, or a `primary` button inside the card |
| A card in an agent chat or dialog (agent tool cards, approvals) | `Card` (`variant="filled" depth={3}`) composed of `Card.Header` with an `Item`, `Card.Body`, `Card.Footer`; a block nested in any card is `Card variant="filled" offset={1}` | A hand-built frame, tiles or pills, or a `primary` button inside the card |
| Loading placeholder, view skeleton | `ListSkeleton` (`Root`, `Row`, `Bar`); `ViewSkeleton` with the view's tabs and `controls` | `animate-pulse` boxes with their own fill |
| Transient notification or persistent notice | `toast` from `@core/component/Toast/Toast` | A second toast service or hand-built global notification overlay |

- **FE-60** Pick the component for the role from the table above, and import
  tabs only from `@ui`. Enforced by ast-grep `tsx-tabs-from-ui`, CI error; the
  Fig editor's panel tabs and the mobile share sheet's `UnderlineTabs` are the
  documented exceptions.
- **FE-61** Tabs are navigation and islands are actions: never put `Tabs` or
  `TabSelector` inside a `HeaderActionGroup` or `ButtonGroup`, and never render
  a tab as a `Button`. A split button (`ButtonGroup` with a menu trigger) is
  its own island; never nest it inside another, including through
  `SidePanel.HeaderActions`. Use `ButtonGroup.Button` for explicit segments and
  `variant="secondary" finish="raised"` for action frames; ordinary Buttons stay
  independent. Enforced by ast-grep `tsx-tabs-not-in-action-group`
  and `tsx-no-button-as-tab`, CI error.
- **FE-62** Lay out a desktop header as one row: title or breadcrumbs, then
  view tabs on the left; islands on the right in the order filters, view
  options, New, Search (detail views: entity actions, sharing, navigation,
  detail toggle). Detail-header groups use `sm` labelled segments and `icon-sm`
  icon-only segments, and detail-header `Tabs` use `size="sm"` (28px controls);
  list-header groups and Tabs (any header with New or Search) use `md` /
  `icon-md`, matching New and Search; so does a bar whose tabs are a 32px
  `TabSelector` (the routine header). A labelled
  action outside an island (`HeaderActionButton`, `ChatWithAgentButton`) is
  32px, so in a detail header give it `grouped` inside a `HeaderActionGroup`.
  Keep 8px between islands. Filter, sort, group, and download live in the header, never
  in a second toolbar row; only active filter chips sit below it (the redesigned Drive
  view's dedicated filter and Ask AI row is the documented exception). A pane's
  top-bar `Tabs` take Tab, Shift+Tab and 1–9 through `useViewTabHotkeys`,
  registered beside them on the split's own scope (`splitRootScope`, which an
  inline preview keeps); a sidebar's navigation and the rest of a view never
  bind Tab. Tabs atop a list that is the sidebar (Chat) are that
  pane's top bar.
- **FE-63** Style controls only through their props (`variant`, `size`, `finish`,
  `fullWidth`); `class` on a control is for placement (margin,
  width, order, shrink). Never resize or recolor a control from a wrapper
  (`[&_button]:size-8`); use an explicit `icon-*` size for icon actions. Put glyph
  sizing on the rendered icon, not on Button or ancestor SVG selectors. Enforced
  for wrappers by ast-grep `tsx-no-descendant-button-styles`, warning.
- **FE-75** Every action in a mobile chrome row (the floating row of tabs and
  actions atop a touch view: sidebar toggle, filters, search, clear,
  Calendar's Today) is a
  `Button variant="ghost" finish="island"` with a 24px glyph: the chrome
  island's fill and hairline edge at 40px, square for `icon-*` sizes, padded
  for a labelled one (a filter count). The row's tabs stay `PillTabs` pills.
  ast-grep `tsx-button-island-finish` (CI error) refuses the `island` class on
  a Button; a fill or size on its `class`, or a tab pill used as an action,
  is left to review.
- Use `variant="primary"` for the main create, save, submit, invite, approve, or continue action. Primary is solid neutral: black with white text in light themes, white with black text in dark themes. Keep existing primary consumers on `primary`, including selected-state controls. Use explicit `variant="accent"` only for separately intended theme-color emphasis. Home/AI chat, channel, and email Send actions use the shared primary `SendButton`, which is flat: no raised edge around the circle in either theme. Keep the shared New launcher (`ViewCreateButton`) on `variant="secondary" finish="raised"`, and retain secondary, outline, ghost, and danger variants for their own roles.
- Quiet Back, Close, Cancel, and unframed inline utility actions use explicit `variant="ghost"`; omitting the variant opts into solid neutral primary emphasis, not accent. Keep intentional framed groups and selected-state actions in their own variants. Size every rendered glyph explicitly, including children passed through action wrappers; Button does not size descendant SVGs.
- Selected reaction chips are a deliberate local exception: `ReactionChip` uses `appearance="bare"` with accent-tint, accent-text, and overlay classes to preserve its soft selected treatment without a new Button variant. Keep unselected reactions on `secondary`.
- Property side-panel pin and add-value actions use standard ghost Buttons at 24px with 16px glyphs and extra-muted resting ink; remove actions use `variant="danger-ghost"` for a transparent resting face, failure-colored ink, and shared danger hover/pressed tokens. Retain shared hover tokens, not `appearance="bare"` or custom surface-hover fills. Keep pin and add-value actions visible; reveal remove and secondary row actions on hover or keyboard focus and keep them available on touch. Order row actions remove, then pin at the right edge, with any add action between them so add and pin sit together; every pin lines up in one column, and a row that can't take an action reserves an empty slot of the same size. Pinned glyphs use accent ink; suppress only the resting pressed fill, retaining the ghost hover token and toggle semantics. Keep editor focus restoration on value triggers, not row actions.
- Current application Button usages trial `secondary` instead of `outline`, including shared wrappers and groups. Keep the outline API and canonical Button gallery examples; do not change outline variants on badges, inputs, or other components.
- Settings actions that previously used inverse-filled `cta` styling use explicit `variant="primary"`, including creation, runtime setup, billing, invitation, and signature-save actions. Keep existing accent, ghost, and destructive actions in their own roles; do not recolor Button descendants from `SettingsPage`.
- Primary, accent, secondary, danger, and success Buttons and ButtonGroup frames automatically use the raised desktop finish and shared glass on touch. Use `finish="flat"` to opt out or `finish="raised"` to frame a ghost/link action. Outline variants, bare controls, and grouped segments always stay flat.
- Follow the [Button and ButtonGroup contract](ui-primitives.md#button-and-buttongroup)
  for accessible names, tooltips, sizing, explicit segments, and activation behavior.
- **FE-64** Components own their state treatments: desktop Tabs share a flat rounded track with an inset selected pill;
  Button uses the semantic pressed fill for its variant. Mark action toggles with
  `aria-pressed`, and expansion triggers with `aria-expanded`. A toggle whose
  label and icon flip with its state (call mic and camera: Mute/Unmute) omits
  `aria-pressed` and keeps one fill. Do not restyle buttons as tabs. Use the same
  grouped `Tabs` pill for the Agents composer's Auto/Chat/Code switch on desktop
  and in the phone drawer; preserve Home's existing track tabs. Keep all tab
  treatments flat: use borders and selected fills, not raised edges, gradients, or shadows.
- **FE-65** Let `Tabs` own its touch styling: set its `touch` prop instead of
  swapping tab components or variants. For overflowing touch header sections,
  use a shared `MobileDrawer` selector instead of a scrolling tab strip.
- **FE-66** Single-line inputs are pills at the control heights, like Buttons:
  build them from `Input`, `InputGroup`, or `SearchBar` (`settings-input` in
  settings rows). Filter chips use the same frame (pill, `edge-button` border,
  control fill) with `overlay-*` hovers, never raw `ink/5` tints.
- **FE-67** Overlays share two surfaces: menus, popovers, floating toolbars, and
  editor panels use `menu-surface`; dialogs use `Dialog` (`elevated-surface`).
  Put a menu's `Layer` inside its portal: `menu-surface` follows the nearest DOM
  layer, or the surface-2 menu token without one, and derives its glass and
  raised controls from that surface.
  Use the shared `createMenuStack`/`MenuStack` for portaled submenus: inherit the
  parent menu's portal host outside its painted content and stack above its
  effective z-index, independently of surface depth; never patch z-order per caller.
  Never give overlay content its own fill, border, or shadow, and never paint a
  fill on a child that reaches the overlay's edge: it covers the dark-mode bevel
  (`menu-surface`'s inset edges). On a `Surface` or
  `Panel`, pass `hideBorder` and keep `rounded-xl bg-surface` (core utilities
  outrank `@utility` classes). Enforced for Kobalte `.Content` and
  `bg-menu-glass` by ast-grep `tsx-overlay-canonical-surface`, CI error; the
  reply composer, mobile drawer, call controls, and fullscreen media viewers
  are the documented exceptions.
- Reuse the same styled items and padded groups for dropdown and context menus; vary only their root, trigger, and content composition.
- **FE-68** Loading placeholders use the shared shimmer: `ListSkeleton.Bar`
  (a pill; pass size and radius) or `skeleton-shimmer bg-skeleton`. A view's
  skeleton is built from `ViewSkeleton` and mirrors its header (title, view
  tabs, and header controls as placeholders), so change the skeleton in the
  same change as the header. Enforced for pulsing boxes by ast-grep
  `tsx-skeleton-shimmer`, CI error.
- **FE-74** Group what belongs together in one container, such as a section's heading with its list, and space items with that container's gap and padding, not margins on the children. Margin is for placing a component against its surroundings, never for spacing inside it.
- Toasts retain their own `--color-toast` surface, border, and light/dark shadows from the main app, not `menu-surface`. Use standalone semantic status icons without badge backgrounds, anchored to the title's first line rather than wrapped action rows. Keep descriptions, custom content, and stacked actions aligned with their title; never add surface colors in toast callers. On desktop, inset close buttons by 8px from the right and, on multiline cards, the top; reserve room so text and actions do not collide. Mobile notices omit the close icon and support swiping left or right. Simple phone notices use content-width pills with 24px between the title and inline actions, including when the action group wraps; rich mobile cards use 92vw clamped between 320px and 480px, never exceeding the available width. Keep desktop and mobile sizing independent.
- Toasts with descriptions or custom content put actions below that content, even when `actionLayout: 'inline'` is requested. Without a description, a single action sits beside the title automatically; multiple actions stack unless `actionLayout: 'inline'` is set. Keep titles short and move names, explanations, and recovery instructions into the description rather than truncating them. Omit trailing periods on short descriptions; retain punctuation in longer explanations. Folder creation and upload notices retain the success check and use `titleIcon` to place a folder glyph beside the folder name and created/uploaded in the title, with no description and one inline Open action. Embedded content keeps stacked actions because it owns its title.
- Preserve the app-update prompt's full title, “A new version of Macro is ready,” and text-only Reload label. Keep the standard neutral toast background and border, an accent Macro logo, and an accent Reload button; keep Maybe later secondary.
- Use optional 16px Macro action icons only when they clarify the action: `arrow-counter-clockwise` for Undo, retry, reload, and reconnect, `arrow-square-out` for Open, and `square-half` for Open split. Keep View and generic forward actions text-only. Set `trailingIcon: true` for Open and Open split; keep Undo and recovery icons before their labels. Keep labelled Dismiss, Not now, and Maybe later buttons text-only; use `x` only for the icon close control and explicit Cancel actions. Android file preparation shows one danger Cancel action and no Dismiss control. Keep primary Buttons and a secondary Dismiss button by default. Set `dismissStyle: 'icon'` on Undo and navigation notices to replace Dismiss with a desktop close icon. Use a compact gap and a ghost `icon-sm` close button that matches the `sm` action's 28px height; mobile keeps the action and swipe dismissal without either close control. When both navigation destinations are offered, put secondary Open split before primary Open. Set `dismissLabel: t('common.notNow')` on optional setup prompt configs and `dismissLabel: t('common.maybeLater')` on recovery and update-ready prompts, except draft-save recovery keeps Save as new draft as its only action with a desktop close icon; preserve existing suppression behavior. Actionless desktop toasts keep the close icon. Use `showCloseButton: false` only to hide the visible dismissal control; it does not change expiry, Escape, swipe, or user-dismiss callbacks. Move caller-owned dismissal effects to `onUserDismiss` instead of adding duplicate Hide actions. Preserve desktop queueing, mobile replacement, and separate persistent regions when changing presentation. `ToastContent` is the shared renderer for isolated gallery regions, not an alternative application service.
- Setup prompts use an accent-colored leading icon for their subject: `calendar` for calendar access and `tray-arrow-down` for history import. Keep primary setup actions and Not now text-only rather than repeating the icon.
- Use danger-colored titles and subject icons on recovery prompts: `envelope` for inbox-only reconnect and email access, `calendar` with the title “Reconnect email and calendar” for combined reconnect, and `plug` for integration reconnect. Draft-save recovery uses the default error icon (`exclamation-mark`) and failure color. Keep descriptions and non-destructive recovery action buttons neutral rather than danger-styled; keep app-update titles neutral.
- Use the shared `Spinner` for loading toasts and custom loading icons; it owns its motion and respects reduced motion. Use `decorative` when surrounding content names the operation, and retain determinate progress bars when progress is known.
- Keep Toast gallery previews isolated from app notifications. App-position examples reuse normal desktop/mobile offsets and queue behavior; clear their synthetic records and timers when switching examples or leaving the page.

Check: `just check` passes the ast-grep rules; the changed bar shows one height,
16px icon glyphs, tabs on the left, and islands only around actions, at desktop
width and narrowed until labels collapse; a changed overlay matches the other
menus (or dialogs) in light and dark mode.
