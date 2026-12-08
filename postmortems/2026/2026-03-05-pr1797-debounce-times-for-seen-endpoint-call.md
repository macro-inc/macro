---
pr: 1797
title: "fix(email): Debounce times for /seen endpoint call"
date: 2026-03-05
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix(email): Debounce times for /seen endpoint call

[#1797](https://github.com/macro-inc/macro/pull/1797), merged 2026-03-05.

## Symptom

_not recorded_

## Root cause

`block-email/component/Block.tsx` did not distinguish a preview from an open thread when configuring the seen debounce.

## Fix

The email block checks whether it is inside a preview panel. It passes a 1,500 ms delay for the preview and a 100 ms delay for an open thread.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
