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
  - "apps/web/src/components/ui/components/Layer.tsx"
  - "apps/web/src/features/crm/components/pipeline-dialog.tsx"
  - "apps/web/src/features/crm/components/stage-requirements-dialog.tsx"
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "apps/web/src/features/crm/views/create-company.tsx"
  - "apps/web/src/features/crm/views/create-contact.tsx"
  - "apps/web/src/features/drive-view/components/folder-composer.tsx"
  - "apps/web/src/features/projects/views/create-project.test.tsx"
  - "apps/web/src/features/projects/views/create-project.tsx"
  - "apps/web/src/features/task-composer/views/shared/task-composer-parts.tsx"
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

`EntityComposer.Root` takes an optional `depth`. The composers whose host
depth didn't match what they paint pass `depth={1}`, a split panel's depth, as
#13463 pinned the calendar composer at 3: the task composer (split, popover
split, template editor), the project composer (and the project template
editor), the folder composer, and the five CRM composers. Every menu inside,
the pill row's and the rest (editor menus, the template selector), is the
standard depth 2. Hosts that omit it inherit as before, so the command menu
composer (depth 2) keeps its menus at 3.

The root wraps its children in `LayerScope`, which sets the Layer depth that
nested layers (menus, popovers, hover cards, nested Layers) measure from
without adding the data-depth marker, so nothing in the composer changes
colour. #13463's relative-depth model and submenu stacking stay.

Three earlier attempts were dropped. One changed the `Dialog`, `Surface`, and
`Panel` depth defaults, which recoloured cards, tabs, and panels inside
dialogs. One pinned every pill row in the primitive, which dropped the command
menu composer's pill menus below its other menus. One pinned only the pill row
with a real Layer, which left the composer's other menus at the host's depth.

Template date pills now draw the composer date pill's face (`PropertyValuePill`
secondary xs, property icon, Start/Due prefix) and keep their rule tooltip.

## How it was found

User report of mismatched composer menus and template pills; traced by reading
the depth each composer's menus resolve to after #13463.

## Prevention

`Dropdown.test.tsx` renders a composer inside each host's Layer structure: a
split panel, the task composer popover, a project composer opened from a
depth-2 menu, the template editor, a CRM dialog, and the depth-2 command menu
composer. It opens a menu in the body and one in the pill row, and asserts
both depths (2, or 3 in the command menu) and that the depth inside the
composer is the host's. Without the fix it gets 1, 3, 1, and 1.
`create-project.test.tsx` opens the real template menu in a project dialog
opened from a depth-2 menu: 2 with the fix, 3 without. Pass the composer to a
test host as a thunk: Solid creates eager JSX outside the host's context.

## Prior art

- [#13463](https://github.com/macro-inc/macro/pull/13463): caused this; its depth table covered page Layers, depth-3 cards, and no Layer, but not dialogs or depth-0 panels in them.
- [#13324](https://github.com/macro-inc/macro/pull/13324): moved template date pills off the shared pill face.
- [#728](https://github.com/macro-inc/macro/pull/728): context crossing a popover-split or dialog boundary must be set at that boundary (portal scope then, Layer depth now).
- [#9644](https://github.com/macro-inc/macro/pull/9644): unified property pills around `PropertyValuePill`; template pills should follow its face.
