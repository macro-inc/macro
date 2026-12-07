---
description: "Controls come from one component per role, at one height per bar, with one selected state, styled only by their own props; overlays share two surfaces."
paths:
  - "apps/web/src/components/**"
  - "apps/web/src/lib/core/component/**"
  - "apps/web/src/features/**/components/**"
  - "apps/web/src/features/**/views/**"
globs: "apps/web/src/components/**,apps/web/src/lib/core/component/**,apps/web/src/features/**/components/**,apps/web/src/features/**/views/**"
alwaysApply: false
---

# Compose controls from the design system

Every bar uses the same few controls, so a new surface looks right by
construction (`/app/component/ui`). Role table, Button policy, toasts, and
exceptions: [design system reference](../../../apps/web/docs/design-system-reference.md).

- **FE-60** Pick the component for the role from the reference's role table;
  import tabs only from `@ui` (ast-grep `tsx-tabs-from-ui`).
- **FE-61** Tabs navigate, islands act: no `Tabs` or `TabSelector` inside a
  `HeaderActionGroup` or `ButtonGroup`, no tab rendered as a `Button`, and no
  split button nested in another island (ast-grep
  `tsx-tabs-not-in-action-group`, `tsx-no-button-as-tab`).
- **FE-62** A desktop header is one row: title or breadcrumbs, then view tabs
  on the left; islands on the right (filters, view options, New, Search).
  Detail headers use `sm` / `icon-sm` (28px), list headers `md` / `icon-md`;
  8px between islands. Filter, sort, group, and download never get a second
  toolbar row. Pane tabs take Tab, Shift+Tab, and 1–9 via `useViewTabHotkeys`.
- **FE-63** Style controls only through props (`variant`, `size`, `finish`,
  `fullWidth`); `class` only places them. Never resize or recolor one from a
  wrapper (ast-grep `tsx-no-descendant-button-styles`).
- **FE-64** Components own their state treatments: `aria-pressed` marks action
  toggles, `aria-expanded` disclosure triggers. Never restyle buttons as tabs;
  tab treatments stay flat (no raised edges, gradients, or shadows).
- **FE-65** Set `Tabs`' `touch` prop; an overflowing touch header uses a
  `MobileDrawer` selector, not a scroll strip.
- **FE-66** Single-line inputs are pills at control heights (`Input`,
  `InputGroup`, `SearchBar`, `settings-input`); filter chips share that frame
  with `overlay-*` hovers, never raw `ink/5` tints.
- **FE-67** Overlays use `menu-surface` or `Dialog` (`elevated-surface`), not custom
  fills, borders, shadows, or edge-reaching child fills (`tsx-overlay-canonical-surface`).
  Put menu content in `MenuLayer`: parent + 1, clamped at 4; explicit `depth`
  overrides win; outside Layers retain the menu fallback; `Dialog` starts a
  depth-1 `LayerRoot` that its own depthless `Panel` takes.
- **FE-68** Content loading is `Skeleton` (`@ui`) at the loaded height, never text,
  spinners, or custom fills; every `<Suspense>` has a `fallback`; only `Spinner` spins
  (ast-grep `tsx-skeleton-shimmer`, `tsx-suspense-*`, `tsx-no-*`, `tsx-animate-spin-*`).
- **FE-74** Group what belongs together in one container spaced by its gap and
  padding; margin only places a component against its surroundings.
- **FE-75** Every action in a mobile chrome row is `Button variant="ghost"
  finish="island"` with a 24px glyph; the row's tabs stay `PillTabs` pills
  (ast-grep `tsx-button-island-finish`).
- Main actions are `variant="primary"` (solid neutral). Quiet Back, Close,
  Cancel, and inline utilities use explicit `variant="ghost"`: omitting the
  variant means primary. `accent` only for intended theme emphasis. Follow the
  [Button contract](ui-primitives.md#button-and-buttongroup).
- Notifications use `toast` (`@core/component/Toast/Toast`) with its own
  surface; callers never add surface colors.

Check: `just check` passes; a changed bar has one height, tabs left, islands
only around actions (desktop and narrowed); overlays match in light and dark.
