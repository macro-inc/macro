---
pr: 3313
title: "fix(core): dismiss mention hover cards on scroll"
date: 2026-05-18
area: "core"
crates: []
paths:
  - "js/app/packages/core/component/HoverCard.tsx"
severity: user-facing
source: enriched
---

# fix(core): dismiss mention hover cards on scroll

[#3313](https://github.com/macro-inc/macro/pull/3313), merged 2026-05-18.

## Symptom

Mention hover cards stayed visible while scrolling with a stationary pointer. A second card could then open alongside the first.

## Root cause

An open `HoverCard` depended on global pointer movement to close, and each instance tracked its state independently. Scrolling under a stationary pointer did not emit that event.

## Fix

`HoverCard.tsx` closes the card through a captured scroll listener. Opening a top-level card also closes previously registered top-level cards.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
