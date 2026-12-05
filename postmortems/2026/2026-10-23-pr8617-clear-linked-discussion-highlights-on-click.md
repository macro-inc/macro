---
pr: 8617
title: "fix(projects): clear linked discussion highlights on click"
date: 2026-10-23
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/project-collaboration.test.tsx"
  - "apps/web/src/features/projects/project-collaboration.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(projects): clear linked discussion highlights on click

[#8617](https://github.com/macro-inc/macro/pull/8617), merged 2026-10-23.

## Symptom

Clicking or tapping a highlighted comment reached through a project discussion link left the highlight visible.

## Root cause

`ProjectDiscussion` did not wire the target dismissal callback used by markdown discussions.

## Fix

Track the current target request in `project-collaboration.tsx` and pass `targetCleared` with the dismissal callback. Clear the highlight without changing the loaded thread and allow highlighting when the target changes.

## How it was found

The PR body records desktop and touch reproduction with fixture comments.

## Prevention

`project-collaboration.test.tsx` checks dismissal without replacing the loaded discussion timeline.

## Prior art

None found.
