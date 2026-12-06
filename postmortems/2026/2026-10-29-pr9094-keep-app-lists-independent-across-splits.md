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
source: enriched
---

# fix(navigation): keep app lists independent across splits

[#9094](https://github.com/macro-inc/macro/pull/9094), merged 2026-10-29.

## Symptom

Opening Chat or Tasks in one desktop split could focus a detail in the other split and leave the requested split unchanged.

## Root cause

View restoration could apply a remembered detail already claimed by another pane or inline preview, triggering entity deduplication.

## Fix

Check router claims for the target pane before restoring a detail in `layoutManager.ts`. Open the requested root list when another desktop pane owns the claim and retain native stack restoration.

## How it was found

_not recorded_

## Prevention

Add two-pane Chat and Tasks coverage in `split-layout/tests/view-restoration.test.tsx`.

## Prior art

None found.
