---
pr: 5185
title: "fix(split-layout): route same-split popover navigations to the active split"
date: 2026-07-26
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layout.ts"
severity: user-facing
source: enriched
---

# fix(split-layout): route same-split popover navigations to the active split

[#5185](https://github.com/macro-inc/macro/pull/5185), merged 2026-07-26.

## Symptom

The task composer's Open toast and description links could do nothing when opening in the current split.

## Root cause

`useSplitLayout().openWithSplit` passed the popover's stub panel handle, whose `replace` method was a no-op.

## Fix

`layout.ts` treats a popover source as having no panel handle. The same-split action resolves to the active split instead.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
