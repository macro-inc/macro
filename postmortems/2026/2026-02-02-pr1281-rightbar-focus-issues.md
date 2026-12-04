---
pr: 1281
title: "fix: Rightbar focus issues"
date: 2026-02-02
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/rightbar/Rightbar.tsx"
severity: user-facing
source: backfilled
---

# fix: Rightbar focus issues

[#1281](https://github.com/macro-inc/macro/pull/1281), merged 2026-02-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Rightbar was triggering the Root Suspense, which was affecting focus when, e.g. loading a Channel. I've added a Suspense around it.

Additionally, RightBar had effects that were triggering globalSplitManager().returnFocus() on page load. These effects have been deferred so that they do not fire on page load.

This has not fixed the Channel focus issues. It has in fact revealed a deeper issue, with the input getting and then losing focus. But this is a step in the right direction.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
