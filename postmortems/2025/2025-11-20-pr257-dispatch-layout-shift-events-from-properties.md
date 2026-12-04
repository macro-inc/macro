---
pr: 257
title: "fix(md): dispatch layout shift events from properties front matter"
date: 2025-11-20
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/comments/commentLayout.ts"
  - "js/app/packages/block-md/component/FrontMatterProperties.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/shared/utils.ts"
severity: user-facing
source: enriched
---

# fix(md): dispatch layout shift events from properties front matter

[#257](https://github.com/macro-inc/macro/pull/257), merged 2025-11-20.

## Symptom

The markdown comment layout missed changes in height from the front matter properties.

## Root cause

`FrontMatterProperties` did not dispatch an internal layout shift when its content changed height, so the layout listener had no signal from those changes.

## Fix

`FrontMatterProperties.tsx` dispatches the layout shift and observes the container height. The shared editor utilities send the notification through a Lexical command. `commentLayout.ts` registers the layout and width listeners with cleanup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
