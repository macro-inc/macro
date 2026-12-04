---
pr: 9094
title: "fix(navigation): keep app lists independent across splits"
date: 2026-10-29
area: "navigation"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/README.md"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/view-restoration.test.tsx"
  - "docs/agent-guide/media/navigation/chat-list-left-split.png"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(navigation): keep app lists independent across splits

[#9094](https://github.com/macro-inc/macro/pull/9094), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Opening an app list in one split could focus a detail already open in another split, leaving the requested split unchanged. This affected Chat and Tasks in either pane: for example, choosing Tasks on the right while a task was open on the left.

## Fix

- Open the requested list when its remembered detail is claimed by another desktop pane or inline preview.
- Preserve entity deduplication, normal restoration, and mobile stack restoration.
- Cover Chat and Tasks in both pane directions, including explicit target handles and independent navigation history.
- Record the skipped restoration in navigation tracing and document the split behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/view-restoration.test.tsx`

## Prior art

_not recorded_
