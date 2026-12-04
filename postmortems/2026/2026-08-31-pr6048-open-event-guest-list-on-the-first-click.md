---
pr: 6048
title: "fix(calendar): open event guest list on the first click"
date: 2026-08-31
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/property/editors/selectors/types.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): open event guest list on the first click

[#6048](https://github.com/macro-inc/macro/pull/6048), merged 2026-08-31.

## Symptom

Creating a new calendar event (and adding another guest after selecting one) often took two clicks to open the guest list. Combobox-specific focus and portal workarounds then clipped the dropup or left search unfocusable.

The composer is a modal dialog. The old guests control was a Kobalte Combobox whose search lived in a portaled list. The first click opened the list and focused search outside the dialog; the dialog focus trap pulled focus back; Combobox treated that as focus-outside and closed.

## Root cause

_not recorded_

## Fix

Use the same stack as create-task assignees:

- `Property.Root` (controlled Kobalte dropdown + virtual anchor)
- `EditorPopover` (body portal, `fitViewport`)
- `PropertyEntitySelector` (plain search input + list, not Combobox)

A modal dropdown on a body portal owns focus the way the create-task menu already does, so the dialog trap no longer closes the list. The body portal plus `fitViewport` also keeps a flipped list visible instead of clipping it inside `Panel.Body`.

Custom invite emails use a new `allowCustomEmail` flag on `PropertyEntitySelector` (`Add {email}`).

`Panel.Body` stays `overflow-hidden`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx`

## Prior art

_not recorded_
