---
pr: 4818
title: "fix: active split emphasis"
date: 2026-07-14
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
severity: user-facing
source: enriched
---

# fix: active split emphasis

[#4818](https://github.com/macro-inc/macro/pull/4818), merged 2026-07-14.

## Symptom

_not recorded_

## Root cause

In `SplitPanel.tsx`, the inactive style used the inverse of the active emphasis predicate, which also matched cases without multiple desktop splits.

## Fix

Use independent predicates for active and inactive emphasis. Limit unfocused styling to an inactive split among multiple desktop splits.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4807](https://github.com/macro-inc/macro/pull/4807): It introduced stronger active-split styling in the same panel.
