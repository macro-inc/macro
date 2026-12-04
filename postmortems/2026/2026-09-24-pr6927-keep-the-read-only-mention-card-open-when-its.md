---
pr: 6927
title: "fix(calendar): keep the read-only mention card open when its chip is clicked"
date: 2026-09-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/HoverCard.test.tsx"
  - "apps/web/src/lib/core/component/HoverCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): keep the read-only mention card open when its chip is clicked

[#6927](https://github.com/macro-inc/macro/pull/6927), merged 2026-09-24.

## Symptom

Clicking a read-only calendar mention made its preview card flash.

## Root cause

Pointer-down on the trigger counted as outside the hover card, so the dismissable layer closed it before the click handler reopened it.

## Fix

The shared `HoverCard.tsx` adds `keepOpenOnTriggerPress`, which cancels outside dismissal for its own trigger. `DocumentMention.tsx` opts in for read-only calendar mentions.

## How it was found

_not recorded_

## Prevention

`HoverCard.test.tsx` exercises the pointer-down passthrough using the real dismissable layer.

## Prior art

None found.
