# Walkthrough: new or changed component

Building or changing a UI component, from picking the control to verifying it.
Follows [`ui.md`](../../../../.agents/rules/web/ui.md),
[`design-system.md`](../../../../.agents/rules/web/design-system.md), and
[`ui-primitives.md`](../../../../.agents/rules/web/ui-primitives.md).

## Steps

1. **Look for it first.** Open `/app/component/ui` and search
   `src/components/ui/components/` and `src/components/` for the role. FE-53:
   extend an `@ui` component rather than writing a one-off button, dialog,
   menu, or input.
2. **Choose the role.** Pick the control from the
   [role table](../design-system.md#control-roles-fe-60) (FE-60). For a header
   or bar, follow [bars and headers](../design-system.md#bars-and-headers)
   (FE-61, FE-62). For a missing role, extend that role's component instead
   of adding a second one (`ui-primitives.md`).
3. **Place it** ([architecture](../architecture.md)):
   - Used by one feature: that feature's `components/` (FE-33), presentation
     from props, no queries.
   - Reused composite across features: `src/components/<kebab-name>/`
     (`view-shell/`, `list/`, `date-selector/`); FE-73, no single-file folder.
   - New primitive: `src/components/ui/components/`, exported from
     `src/components/ui/index.ts`, with a `*.docs.tsx` gallery page and a
     focused `*.test.tsx` ([primitives](../ui-components.md#primitives)).
4. **Compose, don't configure.** FE-26: children and compound parts over
   flags and render props. Compound parts share one context; surfaces shared
   by a block and a view use a provider plus parts
   ([architecture](../architecture.md)). Keep data fetching in the use-case
   view and pass results down ([ui components](../ui-components.md)).
5. **Style through props.** FE-63 and the `ui-primitives` rule: expose `variant`, `size`, `fullWidth`,
   `iconOnly`, never `itemClass`/`labelClass` hooks; `class` only places the
   root. Use semantic tokens (FE-25), gap-based layout (FE-74), and the
   [tokens and spacing](../design-system.md#tokens-and-theming) guidance.
6. **Cover every state.** FE-48: pending, error, empty, and nothing-selected
   each render deliberately. Pending is a `Skeleton` at the loaded size
   ([loading states](../design-system.md#loading-states-fe-68)); a new query
   call site gets its own `Suspense` boundary (FE-29). Pending or
   permission-gated actions render dimmed real UI (FE-22).
7. **Copy.** Every visible string, `aria-label`, and menu label goes through
   `t()` ([i18n](../i18n.md)); keep it minimal
   ([UI copy](../design-system.md#ui-copy)).
8. **Mobile.** FE-54: unless the task says otherwise or the phone behavior is
   obvious, ask how it should behave on mobile. Touch props (`Tabs touch`,
   `finish="island"`) and layout are in [mobile](../mobile.md).
9. **Test.** Follow [testing](../testing.md) and the
   `writing-typescript-unit-tests` skill: test behavior a primitive owns, not
   markup.
10. **Verify.** Run it in the app and the gallery, light and dark, desktop and
    a narrow width ([debugging](../debugging.md)).

## Example: a gallery page

From `src/components/ui/components/Spinner.docs.tsx` (the gallery discovers
`src/components/ui/**/*.docs.tsx` automatically; there is no list to edit):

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

- The control matches its role in the role table; no one-off duplicate of an
  `@ui` component.
- Styling comes from props and semantic tokens; no `class` resizing or
  recoloring a control, no child margins between siblings.
- Loading, error, empty, and nothing-selected states each render.
- All visible text and `aria-label`s use `t()`.
- Mobile behavior decided (or asked) and checked at a phone width.
- A new primitive has a gallery page and tests; `just check` passes.
- Light and dark themes look right in the app.
