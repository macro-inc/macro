---
pr: 2827
title: "fix(icon): make task status icons a little bigger"
date: 2026-04-23
area: "icon"
crates: []
paths:
  - "js/app/packages/macro-icons/square/task-cancelled-circle.svg"
  - "js/app/packages/macro-icons/square/task-created-circle.svg"
  - "js/app/packages/macro-icons/square/task-done-circle.svg"
  - "js/app/packages/macro-icons/square/task-in-progress-circle.svg"
  - "js/app/packages/macro-icons/square/task-in-review-circle.svg"
severity: user-facing
source: enriched
---

# fix(icon): make task status icons a little bigger

[#2827](https://github.com/macro-inc/macro/pull/2827), merged 2026-04-23.

## Symptom

Circular task status icons rendered with a one-unit inset on each side of their 12-unit
canvas.

## Root cause

The SVG circle paths in `js/app/packages/macro-icons/square/` extended from coordinate 1
to 11.

## Fix

`task-cancelled-circle.svg`, `task-created-circle.svg`, `task-done-circle.svg`,
`task-in-progress-circle.svg`, and `task-in-review-circle.svg` expand the outline to the
full canvas. Their internal status marks scale with the outline.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
