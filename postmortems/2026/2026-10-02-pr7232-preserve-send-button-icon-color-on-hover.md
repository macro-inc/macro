---
pr: 7232
title: "fix(ui): preserve send button icon color on hover"
date: 2026-10-02
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/SendButton.tsx"
severity: user-facing
source: enriched
---

# fix(ui): preserve send button icon color on hover

[#7232](https://github.com/macro-inc/macro/pull/7232), merged 2026-10-02.

## Symptom

Hovering over the Send button could make its arrow blend into the button background.

## Root cause

The shared button's base hover text color overrode the explicit icon colors in `SendButton.tsx`.

## Fix

`SendButton` specifies matching hover text colors for both enabled desktop appearances. Its arrow retains the intended contrast while hovered.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
