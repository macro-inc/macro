---
pr: 3843
title: "fix(lightbox): prevent no-op on first image download on iOS"
date: 2026-06-12
area: "lightbox"
crates: []
paths:
  - "js/app/packages/core/component/Lightbox.tsx"
severity: user-facing
source: enriched
---

# fix(lightbox): prevent no-op on first image download on iOS

[#3843](https://github.com/macro-inc/macro/pull/3843), merged 2026-06-12.

## Symptom

On iOS, the first tap on Download could do nothing for a large image in the lightbox.

## Root cause

In `core/component/Lightbox.tsx`, tapping before the blob prefetch finished fell through to a network await. The share call then ran after the transient user activation was lost.

## Fix

The lightbox shows loading and disables Copy and Download while the iOS prefetch is in flight. The share path can use the cached blob within the tap gesture.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
