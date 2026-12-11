---
description: "Shared UI primitives keep Kobalte semantics, semantic tokens, a gallery page, and tests."
paths:
  - "apps/web/src/components/ui/**"
globs: "apps/web/src/components/ui/**"
alwaysApply: false
---

# UI primitives

Applies to `apps/web/src/components/ui`, including shadcn-solid ports. Sizes,
materials, and porting steps are in the
[design system reference](../../../apps/web/docs/design-system-reference.md#primitive-internals).

- Ports keep upstream behavior but expose the local slot-based compound API,
  use semantic tokens instead of upstream palette classes, and ship a
  co-located `*.docs.tsx` gallery page and focused `*.test.tsx` coverage.
- Preserve Kobalte semantics, state attributes, and polymorphic prop types;
  keep accessibility relationships inside the primitive, not at call sites.
- A primitive owns its look on desktop and touch: expose role and size props
  (`variant`, `size`, `fullWidth`, `iconOnly`), not class hooks into its parts
  (`itemClass`, `labelClass`); `class` places the root.
- Before adding a control, check the roles in [`design-system.md`](design-system.md)
  and extend that role's component instead of adding a second one.
- Keep `Input` a thin native control; icons, clear actions, and inline Buttons
  go in `InputGroup` `Addon` slots, with `align` for placement so DOM order
  stays accessible. Addon clicks on native controls don't refocus the input.
- Gate text-entry and value-field rings with `keyboard:focus-visible`, `keyboard:has-focus-visible`,
  or `keyboard:popup-open`, and Button/badge-trigger rings with `keyboard-focus:focus-visible`, which
  also skips a key pressed after a click; native `:focus-visible` matches after pointer focus.

## Button and ButtonGroup

- Keep the shared `Button` and `@ui` import; migrate callers instead of adding
  parallel implementations or legacy-prop adapters.
- Buttons perform actions; navigation uses anchors (`variant="link"` is only a
  look). Name icon-only actions with `aria-label`; tooltips are a string or
  `{ content, placement, disabled, measureTarget, hotkey, shortcut }`. Do not restore `label`,
  root `hotkey`/`shortcut`, `square`, `depth`, `glass`, or `noTouchResize`.
- Sizes `xs`–`xl` (labelled) and `icon-xs`–`icon-xl` (square) have minimum
  heights 24/28/32/40/48px; keep the 36px touch minimum and size glyphs
  separately. `finish="island"` is the 40px mobile chrome action (FE-75);
  `ButtonGroup` takes no island finish.
- Pass only styling fields to Button style helpers: spreading props with
  `children` evaluates Solid getters and can detach memoized content.
- Groups use explicit `ButtonGroup.Button` segments, which inherit size and
  variant, stay flat, and own their states; standalone Buttons never inherit.
- `aria-expanded` marks disclosure, not selection; `aria-pressed` only for real
  toggles. Keep native disabled behavior and polymorphic activation guards.
- A tooltip held open by its owner still hides on Escape: its layer takes
  every Escape while shown, so ignoring it would keep a surrounding dialog open.

## Selection controls

- `Checkbox` for independent values, `RadioGroup` for one choice, `ToggleSwitch`
  for an immediate setting; keep their native inputs, labels,
  controlled/uncontrolled state, and keyboard behavior.
- Size on the root only; never resize internal SVGs or override selection
  colors from callers. Render `Checkbox.Control` or `RadioGroup.ItemControl`
  once per value, with no second Input slot.
