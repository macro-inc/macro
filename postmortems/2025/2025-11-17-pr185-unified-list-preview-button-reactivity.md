---
pr: 185
title: "fix: unified list preview button reactivity"
date: 2025-11-17
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
severity: user-facing
source: enriched
---

# fix: unified list preview button reactivity

[#185](https://github.com/macro-inc/macro/pull/185), merged 2025-11-17.

## Symptom

The split header preview button could keep stale visibility when a split changed between
the unified list and other content.

## Root cause

The preview button in `SplitHeader.tsx` used a one-time early return for the result of
its unified-list check.

## Fix

`js/app/packages/app/component/split-layout/components/SplitHeader.tsx` now derives the
split content check with `createMemo` and renders the button inside `Show`.
`SplitLayout.tsx` passes the preview accessor and setter in the unified-list panel
context.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
