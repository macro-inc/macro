---
pr: 1428
title: "fix(md): fix node accessory position for deeply nested node accessories"
date: 2026-02-09
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/accessory/CodeBoxAccessory.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/directive/glueToElement.ts"
severity: user-facing
source: enriched
---

# fix(md): fix node accessory position for deeply nested node accessories

[#1428](https://github.com/macro-inc/macro/pull/1428), merged 2026-02-09.

## Symptom

Code-box accessories could appear in the wrong position on deeply nested editor nodes.

## Root cause

`glueToElement.ts` used the target's `offsetLeft` and `offsetTop`, which are relative to the offset parent.

## Fix

Compute the accessory coordinates from the target and editor root bounding rectangles. `CodeBoxAccessory.tsx` attaches the positioning function through its element ref.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
