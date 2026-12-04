---
pr: 2662
title: "fix(md): front matter closed by default"
date: 2026-04-17
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/FrontMatterProperties.tsx"
severity: user-facing
source: enriched
---

# fix(md): front matter closed by default

[#2662](https://github.com/macro-inc/macro/pull/2662), merged 2026-04-17.

## Symptom

Markdown document front matter opened by default on desktop.

## Root cause

In `block-md/component/FrontMatterProperties.tsx`, the fallback used `!isMobile()` for every entity type when no preference was set.

## Fix

Keep explicit preferences and default to closed for documents. Preserve the desktop-open default for tasks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
