---
pr: 30
title: "fix(big-chat): macro jump instantiation"
date: 2025-11-10
area: "big-chat"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
severity: user-facing
source: enriched
---

# fix(big-chat): macro jump instantiation

[#30](https://github.com/macro-inc/macro/pull/30), merged 2025-11-10.

## Symptom

_not recorded_

## Root cause

`Root` in `js/app/packages/app/component/Root.tsx` instantiated the root-level `MacroJump` after the router and other children inside `ChannelsContextProvider`.

## Fix

`Root` moves `MacroJump` ahead of the router's `Suspense` boundary so the root-level instance initializes first. It also removes a duplicate call to `clearBodyInlineStyleColor`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
