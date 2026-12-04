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
source: backfilled
---

# fix(projects): clear linked discussion highlights on click

[#8617](https://github.com/macro-inc/macro/pull/8617), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Following a project discussion link highlighted its comment, but clicking the comment left the highlight stuck. Project discussions did not wire the dismissal callback already used by Markdown discussions.

## Fix

- Clear the highlight on click or tap while retaining the linked timeline and expanded replies.
- Keep dismissal through unrelated updates and restore highlighting when the target changes.
- Cover the reproduced interaction and update the task interaction guide.

Screenshots from the actual app with fixture comments, before and after clicking or tapping (private tailnet access):

| Desktop | Touch |
| --- | --- |
| [Before click](http://gab-dev.tail90e751.ts.net:8780/desktop-root-before.png) | [Before tap](http://gab-dev.tail90e751.ts.net:8780/touch-root-before.png) |
| [After click](http://gab-dev.tail90e751.ts.net:8780/desktop-root-after.png) | [After tap](http://gab-dev.tail90e751.ts.net:8780/touch-root-after.png) |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/project-collaboration.test.tsx`

## Prior art

_not recorded_
