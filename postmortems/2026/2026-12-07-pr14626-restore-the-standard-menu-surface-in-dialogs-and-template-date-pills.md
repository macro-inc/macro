---
pr: 14626
title: "fix(ui): restore the standard menu surface in dialogs and template date pills"
date: 2026-12-07
area: "ui"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/docs/design-system-reference.md"
  - "apps/web/src/components/ui/components/Dialog.tsx"
  - "apps/web/src/components/ui/components/Dropdown.test.tsx"
  - "apps/web/src/components/ui/components/Layer.tsx"
  - "apps/web/src/components/ui/components/Surface.tsx"
  - "apps/web/src/components/ui/foundations/surfaces.docs.tsx"
  - "apps/web/src/features/templates/components/template-date-pill.tsx"
severity: user-facing
source: written
---

# fix(ui): restore the standard menu surface in dialogs and template date pills

[#14626](https://github.com/macro-inc/macro/pull/14626), pending merge.

## Symptom

Menus opened from property pills in the project, task, and template composers
no longer matched the app's other menus: some were lighter (depth 3 or 4) and
some darker than the dialog behind them (depth 1). Template start and due date
pills looked unlike the composer's other property pills.

## Root cause

#13463 made a menu one Layer depth above its opener's Solid Layer context,
which survives portals. Desktop `Dialog` never set that context, so a dialog
handed through its opener's depth: the project composer, opened from a depth-2
pill menu, put its pill menus at 3. A dialog whose content is a depthless
`Panel` (the popover split hosting the task composer, the CRM, form, and
database dialogs) reset to depth 0, putting its menus at 1. Separately, #13324
switched template date pills to the outline pill with a flag icon and no
Start/Due prefix.

## Fix

Desktop `Dialog` content starts a `LayerRoot` at a split panel's depth (1). A
depthless `Surface` or `Panel` takes the root's depth until the first Layer
inside it, so dialog menus sit at the standard depth 2 whatever opened the
dialog, while nested surfaces keep their default and #13463's submenu stacking
stays. Template date pills now draw the composer date pill's face
(`PropertyValuePill` secondary xs, property icon, Start/Due prefix) and keep
their rule tooltip.

## How it was found

User report of mismatched composer menus and template pills; traced by reading
the depth each composer's menus resolve to after #13463.

## Prevention

`Dropdown.test.tsx` opens a dialog inside a depth-3 Layer and asserts depth 2
for menus directly in the dialog and inside its depthless `Panel` (submenus 3);
it fails without the fix. FE-67 and the design-system reference describe the
dialog root.

## Prior art

- [#13463](https://github.com/macro-inc/macro/pull/13463): caused this; its depth table covered page Layers, depth-3 cards, and no Layer, but not dialogs or depth-0 panels in them.
- [#13324](https://github.com/macro-inc/macro/pull/13324): moved template date pills off the shared pill face.
- [#728](https://github.com/macro-inc/macro/pull/728): context crossing a popover-split or dialog boundary must be set at that boundary (portal scope then, Layer depth now).
- [#9644](https://github.com/macro-inc/macro/pull/9644): unified property pills around `PropertyValuePill`; template pills should follow its face.
