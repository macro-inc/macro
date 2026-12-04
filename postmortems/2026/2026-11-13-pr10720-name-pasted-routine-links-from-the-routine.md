---
pr: 10720
title: "fix(mentions): name pasted routine links from the routine"
date: 2026-11-13
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/RoutineMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.tsx"
severity: user-facing
source: enriched
---

# fix(mentions): name pasted routine links from the routine

[#10720](https://github.com/macro-inc/macro/pull/10720), merged 2026-11-13.

## Symptom

A pasted routine link could show Loading indefinitely in the composer and in the sent
message.

## Root cause

 `PreviewedRoutineMention` depended on a saved label, which a pasted link did not have.

## Fix

`apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx`
falls back to the routine preview's name when the saved label is empty. It shows Routine
while no name is available.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/RoutineMention.test.tsx`
covers label resolution and fallback. `browser-test/routine-mention.browser.e2e.ts`
checks a pasted link.

## Prior art

None found.
