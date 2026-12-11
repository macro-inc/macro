---
description: "Components, styling, and interaction conventions."
paths:
  - "apps/web/src/components/**/*.tsx"
  - "apps/web/src/lib/core/component/**/*.tsx"
  - "apps/web/src/features/**/components/**/*.tsx"
  - "apps/web/src/features/**/views/**/*.tsx"
globs: "apps/web/src/components/**/*.tsx,apps/web/src/lib/core/component/**/*.tsx,apps/web/src/features/**/components/**/*.tsx,apps/web/src/features/**/views/**/*.tsx"
alwaysApply: false
---

# UI conventions

- **FE-53** Use the shared `@ui` components (`apps/web/src/components/ui`,
  browse at `/app/component/ui`), never a one-off button, dialog, menu, or
  input. Add a missing primitive there with a `*.docs.tsx` page and tests.
- **FE-26** Prefer composition (children, slots, compound parts as in
  `features/channel`) over configuration and render props; reusable parts stay
  small, query-free, and never need a use-case context.
- **FE-22** Pending or permission-gated actions render as a dimmed version of
  the real UI with inline accept/reject controls, not a placeholder icon.
- **FE-23** Disclosure carets rotate 180° to point down when expanded.
- **FE-24** Collapsed or cut-off controls get one shared tooltip (never `title`) adding what they don't show,
  clear of neighbors: `measureTarget`/`TruncatedText`; `TruncatedCellText` in repeated cells (`tooltip_similarity.py`).
- **FE-25** Semantic color tokens only: the Tailwind palette is disabled
  (`--color-*: initial`), so `text-red-500` renders nothing (ast-grep
  `tsx-no-raw-tailwind-palette`). No component-local color mixes.
- **FE-72** Shift lightness with `oklab(from X calc(l ± n) a b)`, never
  `oklch(from X … c h)`: Chrome drops a near-neutral color's hue (pink).
- Theme tokens stay in `index.css`'s one `:root, [data-theme-light]` block and
  its one light override; never append theme blocks elsewhere.
- **FE-27** No `cursor-pointer` (ast-grep `tsx-no-cursor-pointer`).
- **FE-28** Dialogs rely on Kobalte's default autofocus: make the target the
  first tabbable element. Override `onOpenAutoFocus` only for a proven need,
  and check `document.activeElement` on open and reopen in the live app.
- **FE-30** Never hoist Tailwind class strings into constants; extract a
  component or inline the literal (ast-grep `tsx-no-class-string-consts`).
- **FE-32** Style on the markup; `@utility` in `index.css` is only for styles
  shared by many components.
- Menus and pickers: skeletons at the loaded position and size (FE-68); a list
  that can scroll goes in `MenuScrollArea`, which shows its bar on overflow.
- Menu actions share one glyph across header/context/mobile menus
  ([canonical icons](../../../apps/web/src/components/icon/system/README.md#menu-action-icons))
  in normal icon color (accent only for active state). Follow
  [copy rules](../../../apps/web/docs/design-system-reference.md#copy-actions-and-menu-icons)
  and `Dropdown.MultiSelectItem` ([pattern](../../../docs/agent-guide/ui-conventions.md#multiselect-dropdowns)).
- No `toast.success` when the UI already shows the result; reserve it for
  off-screen/unshown outcomes or Undo/Open (`toast.alert`/`toast.loading` otherwise).
- **FE-54** Decide mobile deliberately: a change lands in the desktop view
  unless the task says otherwise, `views/mobile/` changes only on purpose, and
  unless obvious, ask how it should behave on mobile ([`mobile.md`](mobile.md)).

## Query call sites

- **FE-29** A new query call site needs a deliberate `Suspense` boundary:
  `query.data` suspends the nearest ancestor. If that is the app root or the
  route boundary in `routes/Root.tsx`, flag it and ask which is intended.
- **FE-48** Keep cached data on screen through refetch errors: gate on
  `isPending`, never `isSuccess` / `isError`. Every query view handles
  pending, error, empty, and nothing-selected separately.
