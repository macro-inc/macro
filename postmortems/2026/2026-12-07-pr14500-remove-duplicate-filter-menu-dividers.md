---
pr: 14500
title: "fix(notifications): remove duplicate filter menu dividers"
date: 2026-12-07
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/components/inbox-filter-menu.tsx"
  - "apps/web/src/features/notifications-inbox/AGENTS.md"
severity: user-facing
source: written
---

# fix(notifications): remove duplicate filter menu dividers

[#14500](https://github.com/macro-inc/macro/pull/14500), opened 2026-12-07.

## Symptom

The Notifications filter menu showed double horizontal lines above its Type
section and Reset filters action.

## Root cause

`Dropdown.Content` already divides its direct children with `divide-y`.
Two explicit `Dropdown.Separator` children added bordered elements between
sections, duplicating those boundaries.

## Fix

Remove the two explicit separators and let the shared dropdown draw one
line between each of the three sections.

## How it was found

A visual report identified the menu; inspecting its composition and the shared
`Dropdown.Content` implementation exposed the overlapping borders.

## Prevention

Document divider ownership in the feature guide. No new regression test was
added for this styling-only deletion, following the repository's small UI change
policy; existing notification filter tests cover selection behavior.

## Prior art

- [#3385](https://github.com/macro-inc/macro/pull/3385),
  `postmortems/2026/2026-05-19-pr3385-remove-double-border.md`: remove the
  caller-owned border when the surrounding component already draws the boundary.
