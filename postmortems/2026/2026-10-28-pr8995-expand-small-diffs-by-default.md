---
pr: 8995
title: "fix(agents): expand small diffs by default"
date: 2026-10-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/diff-view/DiffView.tsx"
  - "apps/web/src/components/diff-view/README.md"
  - "apps/web/src/components/diff-view/collapse.test.ts"
  - "apps/web/src/components/diff-view/collapse.ts"
  - "apps/web/src/components/diff-view/debug/DiffViewGallery.tsx"
  - "apps/web/src/components/diff-view/debug/fixtures.ts"
  - "apps/web/src/components/diff-view/model/collapse.ts"
  - "apps/web/src/features/changes/README.md"
  - "apps/web/src/features/changes/primitives/create-review-state.test.ts"
  - "apps/web/src/features/changes/primitives/create-review-state.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): expand small diffs by default

[#8995](https://github.com/macro-inc/macro/pull/8995), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Fresh changes captures opened every file, including large diffs. Small edits should remain immediately readable while larger diffs stay compact.

MACRO-01a08c24-5a9c-7f95-b248-a9c44a3a7bd8

## Fix

- Use a shared, named 40-line limit: additions plus deletions at or below 40 open expanded; larger files open collapsed. Apply the same rule on desktop and mobile.
- Preserve individual toggles, expand/collapse-all, and saved choices for an existing capture. A new capture restores size-based defaults; selecting a file still opens it.
- Cover the boundary, arriving files, saved choices, and capture changes with regression tests. Add a 40/41-line example to the existing diff gallery and update the viewer guidance.
- Leave a running preview at https://wolf-macro-google:3010/app/debug/diff-view-ui.

Before: both the 40-line and 41-line files open expanded.



After: the 40-line file stays expanded and the 41-line file starts collapsed. Both screenshots use the existing diff gallery with boundary fixtures.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/diff-view/collapse.test.ts`
- `apps/web/src/features/changes/primitives/create-review-state.test.ts`

## Prior art

_not recorded_
