---
pr: 259
title: "fix(tasks): truncate blocker titles and badge blocked task previews"
date: 2026-12-09
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/component/TaskReference.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/TaskPreviewProperties.test.tsx"
  - "apps/web/src/lib/core/component/TaskPropertiesPreview.tsx"
severity: user-facing
source: written
---

# fix(tasks): truncate blocker titles and badge blocked task previews

[macro-inc/macro-internal#259](https://github.com/macro-inc/macro-internal/pull/259).

## Symptom

Long task titles wrapped onto several lines in the Blocked by hover card and
in the status menu's Blocked by section. A blocked task's preview hover card
showed its status without the blocked badge that task rows show.

## Root cause

`TaskReference`'s linked variant, which both Blocked by lists use, set
`whitespace-normal wrap-anywhere` instead of the unlinked variant's
`truncate`. The preview card's status slot rendered the generic property icon,
which has no blocked state, rather than the row's `TaskStatusIcon`, even though
the card's preview already carried `isBlocked`.

## Fix

The linked variant truncates like the unlinked one. The full title stays in the
button tooltip. The card's status slot renders `TaskStatusIcon` with the
preview's `isBlocked`, at the row's badge size, and the control announces
"Blocked" only when the badge shows (open statuses).

## How it was found

Reported while reviewing the task blocking UI.

## Prevention

`TaskPreviewProperties.test.tsx` fails if the card drops the badge for a
blocked open or empty status, or announces a hidden badge for a closed one.
The truncation is a layout rule, checked in a browser rather than by a unit
test.

## Prior art

- [macro-inc/macro#11844](https://github.com/macro-inc/macro/pull/11844):
  added the dependency surfaces with their own task reference styling; reuse the
  row's status icon and truncation instead of restyling.
