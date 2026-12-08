# UI primitives

Read when adding, porting, or changing a shared component in `@ui`, or composing an `Input` with icons or buttons.

## Add or port a primitive

New primitives go in `src/components/ui/components/` with a co-located `<Name>.docs.tsx` gallery page and focused `<Name>.test.tsx` coverage.

- **DO** check the control roles first and extend the component that already owns the role instead of adding a second one.
- **DO** keep upstream behavior when porting (shadcn-solid and similar), but expose the local slot-based compound API: `Object.assign(Root, { Part })`.
- **DO** replace upstream palette classes with semantic tokens; text inputs use `bg-input`, `border-edge-muted`, `text-ink`, and `text-ink-placeholder`.
- **DO** preserve Kobalte semantics, state attributes (`data-highlighted`, `data-checked`, `data-disabled`), and polymorphic prop types.
- **DO** keep accessibility relationships (labels, `aria-describedby`, roles) inside the primitive, not at call sites.
- **DO** expose role and size props (`variant`, `size`, `fullWidth`, `iconOnly`); `class` only places the root.
- **DON'T** add class hooks into internal parts (`itemClass`, `labelClass`): a primitive owns its look on desktop and touch.
- **DO** keep focus indicators keyboard-only through focus-visible, with visible forced-colors outlines.
- **DO** run `bun run test src/components/ui` from `apps/web` after changing a primitive, and extend the existing test file instead of adding another.

```tsx
function InputGroupRoot(props: InputGroupProps) { /* … */ }

export const InputGroup = Object.assign(InputGroupRoot, {
  Input: InputGroupInput,
  Addon: InputGroupAddon,
  Button: InputGroupButton,
  ClearButton: InputGroupClearButton,
});
```

## Gallery page

The gallery at `/app/component/ui` reads every `*.docs.tsx` file.

- **DO** export `defineDoc({ name, category, exports, import, demos })` as the default export.
- **DO** wrap each demo function in `// #region demo:<id>` and `// #endregion` so the gallery shows its real source.
- **DO** describe in each demo what the user sees and does, not how it is implemented.

```tsx
import { defineDoc } from '@app/features/ui-gallery/types';

// #region demo:copy
function CopyDemo() {
  return (
    <Dropdown>
      <Dropdown.Trigger>Copy</Dropdown.Trigger>
      <Dropdown.Content class="min-w-48">
        <Dropdown.CopyItem onCopy={() => navigator.clipboard.writeText(location.href)}>
          Copy link
        </Dropdown.CopyItem>
      </Dropdown.Content>
    </Dropdown>
  );
}
// #endregion

export default defineDoc({
  name: 'Dropdown',
  category: 'Overlays',
  import: "import { Dropdown } from '@ui';",
  exports: ['Dropdown'],
  demos: [
    { id: 'copy', title: 'Copy from a menu', description: 'The menu closes on select.', render: CopyDemo },
  ],
});
```

## Inputs and InputGroup

- **DO** keep `Input` a thin native control.
- **DO** put icons, clear actions, counters, and inline Buttons in `InputGroup.Addon` slots around exactly one `InputGroup.Input`; the group also offers `InputGroup.Button` and `InputGroup.ClearButton`.
- **DO** place an addon with `align` (`inline-start`, the default, or `inline-end`) so DOM order stays accessible regardless of where it paints.
- **DO** nest an `InputGroup` in a `ButtonGroup` to share one frame with Buttons.
- **DO** rely on addon clicks bubbling to delegated handlers; a click on a native control inside an addon does not refocus the input.
- **DO** gate text-entry and value-field focus rings with `keyboard:focus-visible`, `keyboard:has-focus-visible`, or `keyboard:popup-open`.
- **DON'T** use plain `:focus-visible` for an input ring: it also matches after pointer and touch focus.
- **DON'T** give a raw `<input>` its own border or focus color.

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
