---
pr: 4269
title: "fix(email): allow md area to push vertical size"
date: 2026-06-22
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): allow md area to push vertical size

[#4269](https://github.com/macro-inc/macro/pull/4269), merged 2026-06-22.

## Symptom

The email reply field could not grow vertically as text was added.

## Root cause

`BaseInput.tsx` fixed the wrapper at `h-18` and placed the Markdown textarea in an inner scroll container.

## Fix

Use a minimum height with viewport-relative maximums for mobile and desktop. Remove the inner `Scroll` so the wrapper can grow and scroll once it reaches the maximum.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
