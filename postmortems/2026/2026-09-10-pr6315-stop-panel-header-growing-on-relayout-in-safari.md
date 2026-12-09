---
pr: 6315
title: "fix(ui): stop panel header growing on relayout in Safari"
date: 2026-09-10
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Panel.tsx"
severity: user-facing
source: enriched
---

# fix(ui): stop panel header growing on relayout in Safari

[#6315](https://github.com/macro-inc/macro/pull/6315), merged 2026-09-10.

## Symptom

Hovering successive Command-K items in Safari repeatedly grew the search header.

## Root cause

In `Panel.tsx`, `PanelHeader` used 100% height in an auto-sized grid row. WebKit reused the previous row height and added the header's vertical margins on each relayout.

## Fix

Remove `h-full` from `PanelHeader`. Let grid stretching size the header without percentage height feeding back into the row.

## How it was found

The PR body documents the Safari hover trigger and reports checking the layout mechanism with a minimal grid reproduction in Chromium.

## Prevention

No new regression test added.

## Prior art

None found.
