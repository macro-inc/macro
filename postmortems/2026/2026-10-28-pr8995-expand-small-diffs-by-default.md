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
source: enriched
---

# fix(agents): expand small diffs by default

[#8995](https://github.com/macro-inc/macro/pull/8995), merged 2026-10-28.

## Symptom

A fresh Changes capture expanded every file, including large diffs.

## Root cause

`createDiffCollapse` received only file paths and did not base initial expansion on change size.

## Fix

`DiffView.tsx` passes full file data to shared collapse state. Files with at most 40 additions plus deletions start expanded, while larger files start collapsed. Existing per-capture choices and toggles still override defaults.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/diff-view/collapse.test.ts` and `apps/web/src/features/changes/primitives/create-review-state.test.ts` cover the boundary and state across capture changes.

## Prior art

None found.
