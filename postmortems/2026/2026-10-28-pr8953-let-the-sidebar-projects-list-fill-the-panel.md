---
pr: 8953
title: "fix(projects): let the sidebar projects list fill the panel"
date: 2026-10-28
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/views/projects-sidebar.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
severity: user-facing
source: backfilled
---

# fix(projects): let the sidebar projects list fill the panel

[#8953](https://github.com/macro-inc/macro/pull/8953), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The Tasks sidebar capped **My projects** at a fixed 13rem, so the list clipped and scrolled inside a small box while the panel below it sat empty. The import card at the bottom took layout space and pushed the list up.

## Fix

- The projects section grows to fill the sidebar's remaining height when expanded, and its list scrolls within that space (minimum 10rem).
- The Tasks import card overlays the bottom of the sidebar instead of taking layout space.

| Card dismissed | Card showing |
| --- | --- |
|  |  |

Before:

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
