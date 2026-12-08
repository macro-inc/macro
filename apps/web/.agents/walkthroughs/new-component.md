# New or changed component

Read when building or changing a UI component, from picking the control to verifying it.

## 1. Look for it first

- Open `/app/component/ui` in the running app and search `@ui` and the shared composites for the role you need.
- Extend an `@ui` component rather than writing a one-off button, dialog, menu, or input (FE-53): [primitives](../ui-components/primitives.md).

## 2. Choose the role

- Pick the control for the job from the role table (FE-60): [control roles](../design-system/control-roles.md).
- For a header or bar, follow the bar rules (FE-61, FE-62): [bars and headers](../design-system/bars-and-headers.md).
- For a role with no component yet, extend the nearest role's component instead of adding a second one: [primitives](../ui-components/primitives.md).
- Buttons and their variants: [buttons](../design-system/buttons.md); menus, popovers, and dialogs: [menus](../ui-components/menus.md), [popovers](../ui-components/popovers.md), [dialogs](../ui-components/dialogs.md).

## 3. Place it

- Used by one feature: that feature's `components/`, presentation from props, no queries (FE-33).
- A composite reused across features: `src/components/<kebab-name>/` (like `view-shell/`, `list/`, `date-selector/`), with no single-file folder (FE-73).
- A new primitive: `src/components/ui/components/`, exported from `@ui`, with a `*.docs.tsx` gallery page and a focused `*.test.tsx`: [primitives](../ui-components/primitives.md).
- Placement and imports in general: [architecture](../architecture/overview.md).

## 4. Compose, don't configure

- Use children and compound parts over flags and render props (FE-26): [ui components](../ui-components/overview.md).
- Give compound parts one shared context, and use a provider plus parts for a surface shared by a block and a view: [compound components](../architecture/compound-components.md).
- Keep data fetching in the use-case view and pass results down: [ui components](../ui-components/overview.md).

## 5. Style through props

- Expose `variant`, `size`, `fullWidth`, and `iconOnly`, never `itemClass` or `labelClass` hooks; `class` only places the root (FE-63): [primitives](../ui-components/primitives.md).
- Use semantic tokens (FE-25): [design system](../design-system/overview.md).
- Lay siblings out with `gap`, not child margins (FE-74): [spacing](../design-system/spacing.md).

## 6. Cover every state

- Render pending, error, empty, and nothing-selected each deliberately (FE-48).
- Show pending as a `Skeleton` at the loaded size (FE-68): [loading states](../design-system/loading-states.md).
- Give a new query call site its own `Suspense` boundary (FE-29): [queries](../data/queries.md).
- Render pending or permission-gated actions as dimmed real UI (FE-22).

## 7. Write the copy

- Send every visible string, `aria-label`, and menu label through `t()`: [i18n](../i18n/overview.md).
- Keep it minimal: [UI copy](../design-system/ui-copy.md).

## 8. Decide mobile behavior

- Unless the task says so or the phone behavior is obvious, ask how it should behave on mobile (FE-54): [mobile](../mobile/overview.md).
- Touch props (`Tabs touch`, `finish="island"`) and phone layout: [layout and chrome](../mobile/layout-and-chrome.md), [tabs](../design-system/tabs.md).

## 9. Test

- Test behavior the component owns, not its markup, with the `writing-typescript-unit-tests` skill: [testing](../testing/overview.md).

## 10. Verify

- Run it in the app and in the gallery, in light and dark themes, at desktop and a narrow width: [debugging](../debugging/overview.md).

## Example: a gallery page

The gallery finds every `*.docs.tsx` under `src/components/ui/` on its own; there is no list to edit.

```tsx
// #region demo:sizes
function SizesDemo() {
  return (
    <div class="flex items-center gap-6 text-ink-muted">
      <Spinner size="sm" />
      <Spinner size="md" />
    </div>
  );
}
// #endregion

export default defineDoc({
  name: 'Spinner',
  category: 'Feedback',
  description: 'A current-color loading ring with a quiet track, rounded arc, and reduced-motion support.',
  import: "import { Spinner } from '@ui';",
  demos: [{ id: 'sizes', title: 'Sizes', render: SizesDemo }],
  guidelines: {
    do: ['Give standalone spinners a label that describes the pending operation.'],
    dont: ['Add a second spin animation to a spinner or its parent.'],
  },
});
```

## Check

- [ ] The control matches its role in the role table; no one-off duplicate of an `@ui` component.
- [ ] Styling comes from props and semantic tokens; no `class` resizing or recoloring a control, no child margins between siblings.
- [ ] Loading, error, empty, and nothing-selected states each render.
- [ ] All visible text and `aria-label`s use `t()`.
- [ ] Mobile behavior decided (or asked) and checked at a phone width.
- [ ] A new primitive has a gallery page and tests; `just check` passes.
- [ ] Light and dark themes look right in the app.
