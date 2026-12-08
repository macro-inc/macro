---
pr: 13085
title: "fix(toast): keep tablet notices above the floating bottom bar"
date: 2026-12-02
area: "toast"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Toast.docs.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
severity: user-facing
source: enriched
---

# fix(toast): keep tablet notices above the floating bottom bar

[#13085](https://github.com/macro-inc/macro/pull/13085), merged 2026-12-02.

## Symptom

On a tablet, a Marked as Done toast could cover Mail's thread navigation and Done controls.

## Root cause

`ToastRegion.tsx` used fixed desktop bottom spacing at tablet widths without accounting for floating touch chrome.

## Fix

The stack on touch uses the measured bottom content inset plus 12 pixels, with its existing 20-pixel minimum. `Toast.docs.tsx` applies the same rule in the gallery preview.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8707](https://github.com/macro-inc/macro/pull/8707): Earlier work to keep persistent notices away from touch controls.
