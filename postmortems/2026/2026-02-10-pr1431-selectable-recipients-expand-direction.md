---
pr: 1431
title: "fix(email): Selectable recipients, expand direction"
date: 2026-02-10
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
severity: user-facing
source: enriched
---

# fix(email): Selectable recipients, expand direction

[#1431](https://github.com/macro-inc/macro/pull/1431), merged 2026-02-10.

## Symptom

Expanding or collapsing an email header made the message list jump. Users also could not select the expanded recipient text.

## Root cause

`EmailMessageTopBar.tsx` changed header height without compensating for the message list's `flex-col-reverse` scroll geometry. The expanded header lacked selectable styling.

## Fix

`toggleExpandedHeader` records the old scroll position and height, then subtracts the height delta from `scrollTop` after layout. `ExpandedHeader` makes its text selectable.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#770](https://github.com/macro-inc/macro/pull/770): Earlier fix for scroll jumps in the email message view.
