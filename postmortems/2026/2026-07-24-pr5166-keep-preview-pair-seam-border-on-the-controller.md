---
pr: 5166
title: "fix(split-layout): keep Preview Pair seam border on the Controller"
date: 2026-07-24
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
severity: user-facing
source: enriched
---

# fix(split-layout): keep Preview Pair seam border on the Controller

[#5166](https://github.com/macro-inc/macro/pull/5166), merged 2026-07-24.

## Symptom

Switching focus between the Preview Controller and Viewer shifted both panels' content by one pixel.

## Root cause

In `SplitPanel.tsx`, active state determined which member of the pair drew the seam border.

## Fix

Keep the right seam border on the Controller and suppress the Viewer's left seam border across focus changes. Style the seam for focus without changing its width.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5148](https://github.com/macro-inc/macro/pull/5148): Introduced the Controller seam border behavior that regressed on focus changes.
