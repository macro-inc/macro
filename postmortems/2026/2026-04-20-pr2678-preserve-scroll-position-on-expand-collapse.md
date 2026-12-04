---
pr: 2678
title: "fix(list): preserve scroll position on expand/collapse"
date: 2026-04-20
area: "list"
crates: []
paths:
  - "js/app/packages/entity/src/components/CollapsibleList.tsx"
severity: user-facing
source: enriched
---

# fix(list): preserve scroll position on expand/collapse

[#2678](https://github.com/macro-inc/macro/pull/2678), merged 2026-04-20.

## Symptom

Repeatedly expanding and collapsing search hits made the scroll position drift.

## Root cause

`CollapsibleList.collapse` manually adjusted `scrollTop` for the row height change even though Virtua already compensated for resizing.

## Fix

`CollapsibleList.tsx` removes the manual compensation and its scroll-container plumbing. A single toggle handles both changes in visibility and leaves anchoring to Virtua.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
