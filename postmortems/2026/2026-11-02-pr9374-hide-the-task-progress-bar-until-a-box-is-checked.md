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
source: backfilled
---

# fix(md): hide the task progress bar until a box is checked

[#9374](https://github.com/macro-inc/macro/pull/9374), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

With nothing checked, the inline task progress chip showed an empty bar beside 0/N, which looked wide and was unclear without hovering.

## Fix

The chip shows only the count until at least one box is checked; the bar appears once progress starts. The tooltip is unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
