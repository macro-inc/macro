---
pr: 41
title: "fix: mobile focus issue on channel replies"
date: 2025-11-11
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix: mobile focus issue on channel replies

[#41](https://github.com/macro-inc/macro/pull/41), merged 2025-11-11.

## Symptom

On mobile, a channel reply input could fail to take focus.

## Root cause

`BaseInput` installed an `IntersectionObserver` that called `blurMarkdownArea` when the reply container stopped intersecting the viewport and still contained the active element.

## Fix

`BaseInput.tsx` removes the observer setup. A reply input can keep focus when its container leaves the viewport.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
