---
pr: 8196
title: "fix(forms): keep poll 100% on one line"
date: 2026-10-16
area: "forms"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-form/components/poll/poll-bars.test.tsx"
  - "apps/web/src/features/block-form/components/poll/poll-bars.tsx"
severity: user-facing
source: enriched
---

# fix(forms): keep poll 100% on one line

[#8196](https://github.com/macro-inc/macro/pull/8196), merged 2026-10-16.

## Symptom

A channel poll could wrap a unanimous result onto two lines, separating the percent sign.

## Root cause

`poll-bars.tsx` used a 32 px percentage column, narrower than the rendered 100% label.

## Fix

`PollBars` uses a fixed 40 px column and prevents wrapping. The percentage stays right aligned.

## How it was found

A screenshot showed 100% on two lines.

## Prevention

`apps/web/src/features/block-form/components/poll/poll-bars.test.tsx` covers 0% and 100% labels.

## Prior art

None found.
