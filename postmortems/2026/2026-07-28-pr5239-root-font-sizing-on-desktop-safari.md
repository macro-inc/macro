---
pr: 5239
title: "Fix root font sizing on desktop Safari"
date: 2026-07-28
area: "unknown"
crates:
  - "web"
paths:
  - "apps/web/src/index.css"
severity: user-facing
source: enriched
---

# Fix root font sizing on desktop Safari

[#5239](https://github.com/macro-inc/macro/pull/5239), merged 2026-07-28.

## Symptom

The app looked zoomed out in desktop Safari because rem-based dimensions shrank.

## Root cause

The base HTML rule in `apps/web/src/index.css` set `-apple-system-body` globally. On desktop Safari it resolved to the system body font size, about 13 px.

## Fix

Apply the font only for a coarse pointer. Desktop Safari can use its default root font size, while touch devices retain Dynamic Type.

## How it was found

The PR body records the desktop Safari size discrepancy compared with Chrome.

## Prevention

No new regression test added.

## Prior art

None found.
