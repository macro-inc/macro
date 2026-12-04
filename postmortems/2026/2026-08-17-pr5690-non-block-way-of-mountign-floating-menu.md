---
pr: 5690
title: "fix(md): non-block way of mountign floating menu"
date: 2026-08-17
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/MarkdownPopup.tsx"
severity: user-facing
source: enriched
---

# fix(md): non-block way of mountign floating menu

[#5690](https://github.com/macro-inc/macro/pull/5690), merged 2026-08-17.

## Symptom

_not recorded_

## Root cause

`MarkdownPopup` relied on `blockElementSignal` to locate the floating menu's mounting and measurement context.

## Fix

`MarkdownPopup.tsx` resolves the portal scope from the editor root and observes its bounds. This allows positioning when the editor is mounted outside a block.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
