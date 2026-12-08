# Selection

Read when marking a row, card, or option as selected or highlighted, or using a checkbox, radio, or switch.

## Selected, highlighted, active

| State | Treatment | Token |
| --- | --- | --- |
| Chosen or checked item | Tinted fill plus accent ring: `bg-selected ring-1 ring-inset ring-accent` | `--color-selected` |
| Checked `Checkbox` or `RadioGroup` | Accent fill: `data-checked:bg-accent` | — |
| Keyboard-highlighted command palette row | Neutral `bg-active` | `--color-active` |
| Highlighted Dropdown or Select row | `data-highlighted:bg-ink/5` (built into the rows) | — |
| Highlighted list row, highlighted selected list row | List tokens | `--color-list-highlighted`, `--color-list-selected-highlighted` |

- **DON'T** mark selection with a colored left border on a rounded container.
- **DO** mark selection in ink, never accent, in mobile chrome and drawers.
- **DO** present the options of a multi-select as checkbox rows (`Dropdown.MultiSelectItem`), not as active pills; independent settings stay `Dropdown.CheckboxItem`.
- **DO** mark a single-select menu's chosen row with a trailing `SingleSelectCheck`.

```tsx
<div class={cn('min-w-0', isSelected() && 'rounded-lg bg-selected ring-1 ring-inset ring-accent')}>
  {/* row */}
</div>
```

## Selection controls

- **DO** use `Checkbox` for independent values, `RadioGroup` for one choice, and `ToggleSwitch` for a setting that applies immediately.
- **DO** keep their native inputs, labels, controlled and uncontrolled state, and keyboard behavior.
- **DO** render `Checkbox.Control` or `RadioGroup.ItemControl` once per value, with no second input slot.
- **DO** size the control on its root (`size`); never resize internal SVGs or override selection colors from a caller.
- **DO** use `InlineCheckbox` only as `aria-hidden` decoration inside a row that owns selection, focus, and input semantics, such as entity list rows inside `MultiSelectCheckbox`.

```tsx
<Checkbox checked={props.checked} onChange={props.onChange}>
  <Checkbox.Control />
  <Checkbox.Label class="text-sm">{props.label}</Checkbox.Label>
</Checkbox>
```

## Built-in look

These are owned by the components; don't recreate them.

- Checked and indeterminate controls fill with accent; check marks and radio dots use `button-accent-ink`; unchecked faces are transparent.
- Checkbox and radio sizes `sm`, `md` (default), and `lg` are 14, 16, and 20px.
- `ToggleSwitch` sizes are `xs` 28×14, `compact` 28×16, `sm` (default) 32×16, `md` 40×20, and `lg` 40×24.
- A switch's thumb stays white with a secondary border; only the track turns accent.
- Check and switch motion is CSS-only and respects reduced motion.
