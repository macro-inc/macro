---
pr: 9374
title: "fix(md): hide the task progress bar until a box is checked"
date: 2026-11-02
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/status/Progress.tsx"
severity: user-facing
source: enriched
---

# fix(md): hide the task progress bar until a box is checked

[#9374](https://github.com/macro-inc/macro/pull/9374), merged 2026-11-02.

## Symptom

An inline task progress chip showed an empty bar next to the count when no checklist
boxes were checked.

## Root cause

 `ProgressChip` always rendered the progress track, even at zero completed items.

## Fix

`apps/web/src/lib/core/component/LexicalMarkdown/component/status/Progress.tsx` renders
the bar only once `stats.completed` exceeds zero. The count remains visible before
progress starts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
