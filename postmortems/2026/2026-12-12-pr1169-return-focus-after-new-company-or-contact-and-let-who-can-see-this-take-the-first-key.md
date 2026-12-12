---
pr: 1169
title: "fix(crm): return focus after New company or contact and let Who can see this take the first key"
date: 2026-12-12
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/creation-adapter.ts"
  - "apps/web/src/features/crm/components/return-focus.ts"
  - "apps/web/src/features/crm/crm-create.tsx"
  - "apps/web/src/features/crm/views/create-company.tsx"
  - "apps/web/src/features/crm/views/create-contact.tsx"
  - "apps/web/src/features/crm/views/record-privacy-menu.tsx"
severity: user-facing
source: written
---

# fix(crm): return focus after New company or contact and let Who can see this take the first key

## Symptom

Opened with the keyboard from the Create CRM record menu, New company and New
contact closed on Escape with focus on the page body, so the next Tab started
from the top of the page. On a record, Who can see this sometimes ignored the
first ArrowDown or Enter after it opened: the first ArrowDown only reached
Team, and the first Enter did nothing.

## Root cause

The create dialogs are mounted once for the app and opened from a signal, so
they have no trigger of their own. Kobalte restores focus to what had it as
the dialog opened, which was the menu item, and that item left with its menu.

Who can see this reads the record's eligibility only as it opens, so it opened
on its loading row. The shared Dropdown highlights the first item once, at
open; with no item yet, focus stayed on the menu itself, and nothing
highlighted the choices when they arrived.

## Fix

The create launcher remembers what opened each dialog, using the menu's
trigger (its aria-labelledby) when that was one of the menu's items, and the
dialogs give focus back to it through onCloseAutoFocus with the existing
returnFocusTo. Who can see this runs the shared first-item highlight again
when its state leaves loading, outside touch, so a late load behaves like a
ready open.

## How it was found

A dev walk of private CRM records (keyboard pass on the company picker and the
owner's privacy menu).

## Prevention

Functional specs: crm-create-focus (create menu, launcher and both dialogs,
keyboard and mouse; fails on the old code with focus on the body) and a held
privacy read in crm-record-privacy (fails on the old code with Team never
focused).

## Prior art

- #542 returned focus to pipeline actions when its signal-opened dialogs
  close: a dialog without a trigger needs an explicit onCloseAutoFocus target.
- #14774 replaced #14449's remembered opener with the dropdown's trigger: a
  menu item opener is gone by close, so its trigger stands in, as here.
- #5525 introduced highlightFirstMenuItemOnOpen, which runs once at open;
  menus whose items load later need it run again when they arrive.
