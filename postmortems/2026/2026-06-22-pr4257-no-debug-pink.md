---
pr: 4257
title: "fix(md): no debug pink"
date: 2026-06-22
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
severity: user-facing
source: enriched
---

# fix(md): no debug pink

[#4257](https://github.com/macro-inc/macro/pull/4257), merged 2026-06-22.

## Symptom

A Markdown editor container showed a pink debug tint.

## Root cause

A `bg-[pink]/20` utility remained on the container in `js/app/packages/block-md/component/MarkdownEditor.tsx`.

## Fix

Remove the debug background class. The container no longer gets the pink tint.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
