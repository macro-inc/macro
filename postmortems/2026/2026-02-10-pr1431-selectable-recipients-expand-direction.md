---
pr: 1431
title: "fix(email): Selectable recipients, expand direction"
date: 2026-02-10
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
severity: user-facing
source: backfilled
---

# fix(email): Selectable recipients, expand direction

[#1431](https://github.com/macro-inc/macro/pull/1431), merged 2026-02-10.

## Symptom

_not recorded_

## Root cause

The message list uses `flex-col-reverse` layout, which causes content above to shift when the header expands. This PR adds scroll compensation logic to maintain a stable viewing experience.

## Fix

- **Scroll position stability**: Fixed an issue where expanding/collapsing the email header would cause the message list to jump unexpectedly. The component now compensates for scroll position changes when toggling the header, keeping the visual position stable.
- **Selectable recipients**: Made the expanded header text selectable, allowing users to copy email addresses and other header information.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
