---
pr: 8335
title: "fix(forms): strengthen poll result bar fills"
date: 2026-10-21
area: "forms"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-form/components/poll/poll-bars.tsx"
severity: user-facing
source: enriched
---

# fix(forms): strengthen poll result bar fills

[#8335](https://github.com/macro-inc/macro/pull/8335), merged 2026-10-21.

## Symptom

The result bar for the viewer's poll choice could blend into its background, and other choices had barely visible fills.

## Root cause

`poll-bars.tsx` used the same accent background for the voted option and its fill, and a low-contrast active token for other fills.

## Fix

The poll result bars use `bg-accent/20` for the voted option and `bg-ink/10` for the other options. Both fills stand out against their tracks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8196](https://github.com/macro-inc/macro/pull/8196): Fixed percentage wrapping in the same poll result rows.
