---
pr: 3659
title: "fix(md): format tools - add active variant to active styles"
date: 2026-05-29
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/FormatTools.tsx"
  - "js/app/packages/ui/components/Button.tsx"
severity: user-facing
source: enriched
---

# fix(md): format tools - add active variant to active styles

[#3659](https://github.com/macro-inc/macro/pull/3659), merged 2026-05-29.

## Symptom

Markdown formatting controls could omit or inconsistently show the current format, and inline tooltips used the command-menu shortcut.

## Root cause

The active inline style was a class override on a ghost button and the toolbar used a generic shortcut token.

## Fix

Use selection-aware active variants in `FormatTools.tsx` and expose active state in the format menus. Give the inline formatting actions human-readable labels and their own shortcuts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
