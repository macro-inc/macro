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
  - "apps/web/src/features/crm/components/pipeline-dialog.tsx"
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

`EntityComposer.Properties` takes an optional `depth`. The hosts whose depth
didn't match their pill menus pass `depth={1}`, a split panel's depth, as
#13463 pinned the calendar composer at 3: the task composer (split, popover
split, template editor), the project composer, the folder composer, and the
CRM contact and pipeline dialogs. Their pill menus are the standard depth 2.
Hosts that omit it inherit as before, so the command menu composer (depth 2)
keeps its pill menus at 3 beside its other menus. The Layer wraps only the
row's children, so the dialogs and panels around it keep their colours, and
#13463's relative-depth model and submenu stacking stay.

Two earlier attempts were dropped. One changed the `Dialog`, `Surface`, and
`Panel` depth defaults, which recoloured cards, tabs, and panels inside
dialogs. The other pinned every pill row in the primitive, which dropped the
command menu composer's pill menus below its other menus.

Template date pills now draw the composer date pill's face (`PropertyValuePill`
secondary xs, property icon, Start/Due prefix) and keep their rule tooltip.

## How it was found

User report of mismatched composer menus and template pills; traced by reading
the depth each composer's menus resolve to after #13463.

## Prevention

`Dropdown.test.tsx` renders the pill row inside each host's Layer structure:
a split panel, the task composer popover, a project composer opened from a
depth-2 menu, the template editor, and the depth-2 command menu composer. It
asserts each pill menu's depth (2, or 3 in the command menu) and that the
surface around the row keeps its depth. Without the fix it gets 1, 3, and 1.
`create-project.test.tsx` checks that the real project composer pins its row
in its dialog. Pass the row to a test host as a thunk: Solid creates eager
JSX outside the host's Layer context.

## Prior art

- [#13463](https://github.com/macro-inc/macro/pull/13463): caused this; its depth table covered page Layers, depth-3 cards, and no Layer, but not dialogs or depth-0 panels in them.
- [#13324](https://github.com/macro-inc/macro/pull/13324): moved template date pills off the shared pill face.
- [#728](https://github.com/macro-inc/macro/pull/728): context crossing a popover-split or dialog boundary must be set at that boundary (portal scope then, Layer depth now).
- [#9644](https://github.com/macro-inc/macro/pull/9644): unified property pills around `PropertyValuePill`; template pills should follow its face.
