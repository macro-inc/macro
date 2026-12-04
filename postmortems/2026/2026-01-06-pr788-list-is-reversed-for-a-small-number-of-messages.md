---
pr: 788
title: "fix(channel): List is reversed for a small number of messages"
date: 2026-01-06
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): List is reversed for a small number of messages

[#788](https://github.com/macro-inc/macro/pull/788), merged 2026-01-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Changes the `height` of the `VList` to be 100% so that viewport size and `scrollTop` is correctly calculated by `virtua`. Adds `margin-bottom: auto` to the internal div child of `VList` so that the content still starts from the top, otherwise because of `flex-direction: column-reverse` the content would start from the bottom of the viewport.

The bug was caused by `virtua` calculating whether the list is reversed or not incorrectly. The closed PR #787 contains another solution to the bug by patching `virtua` to solve the incorrect measurement

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
