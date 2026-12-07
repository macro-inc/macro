---
pr: 14626
title: "fix(ui): restore standard pill menus and date pills in composers"
date: 2026-12-07
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/docs/design-system-reference.md"
  - "apps/web/src/components/ui/components/Dropdown.test.tsx"
  - "apps/web/src/components/ui/components/EntityComposer.tsx"
  - "apps/web/src/features/templates/components/template-date-pill.tsx"
severity: user-facing
source: written
---

# fix(ui): restore standard pill menus and date pills in composers

[#14626](https://github.com/macro-inc/macro/pull/14626), pending merge.

## Symptom

Menus opened from property pills in the project, task, and template composers
no longer matched the app's other menus: some were lighter (depth 3 or 4) and
some darker than the dialog behind them (depth 1). Template start and due date
pills looked unlike the composer's other property pills.

## Root cause

#13463 made a menu one Layer depth above its opener's Solid Layer context,
which survives portals. Composer pill rows had no Layer of their own, so a
dialog handed through its opener's depth: the project composer, opened from
a depth-2 pill menu, put its pill menus at 3. A dialog whose content is a depthless
`Panel` (the popover split hosting the task composer, the CRM, form, and
database dialogs) reset to depth 0, putting its menus at 1. Separately, #13324
switched template date pills to the outline pill with a flag icon and no
Start/Due prefix.

## Fix

The pill row every entity composer shares (`EntityComposer.Properties`) pins
`Layer depth={1}`, as #13463 pinned the calendar composer at 3, so pill menus
are the standard depth 2 in a split, the popover split, the template editor,
or a project composer opened from a menu. Pill faces don't read the layer
surface, so nothing else in those hosts changes colour, and #13463's
relative-depth model and submenu stacking stay. A first attempt changed
`Dialog`, `Surface`, and `Panel` depth defaults instead; it was dropped
because it also recoloured cards, tabs, and panels inside dialogs. Template
date pills now draw the composer date pill's face (`PropertyValuePill`
secondary xs, property icon, Start/Due prefix) and keep their rule tooltip.

## How it was found

User report of mismatched composer menus and template pills; traced by reading
the depth each composer's menus resolve to after #13463.

## Prevention

`Dropdown.test.tsx` renders the pill row inside each host's Layer structure
(split panel, task composer popover, project composer opened from a depth-2
menu, template editor) and asserts depth 2 for its menu (submenu 3) while the
surface around the row keeps its depth; without the fix it gets 1, 3, and 1.
The design-system reference says hosts whose depth varies pin their own Layer.
A row's children must be created inside the host, not passed eagerly, or the
test reads no Layer context at all.

## Prior art

- [#13463](https://github.com/macro-inc/macro/pull/13463): caused this; its depth table covered page Layers, depth-3 cards, and no Layer, but not dialogs or depth-0 panels in them.
- [#13324](https://github.com/macro-inc/macro/pull/13324): moved template date pills off the shared pill face.
- [#728](https://github.com/macro-inc/macro/pull/728): context crossing a popover-split or dialog boundary must be set at that boundary (portal scope then, Layer depth now).
- [#9644](https://github.com/macro-inc/macro/pull/9644): unified property pills around `PropertyValuePill`; template pills should follow its face.
