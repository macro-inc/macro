---
pr: 2544
title: "fix[mobile-soup]: notification stack click handler"
date: 2026-04-13
area: "unknown"
crates: []
paths:
  - "js/app/packages/entity/src/extractors-notification/mobile-notification-stacks.tsx"
severity: user-facing
source: enriched
---

# fix[mobile-soup]: notification stack click handler

[#2544](https://github.com/macro-inc/macro/pull/2544), merged 2026-04-13.

## Symptom

Tapping a mobile notification stack row did not open its latest notification.

## Root cause

In `mobile-notification-stacks.tsx`, the stack row layout did not pass through a click handler.

## Fix

Wire both mobile stack row layouts to open the most recent notification through the global split manager. Mark the notification read after opening it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
