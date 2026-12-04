---
pr: 1281
title: "fix: Rightbar focus issues"
date: 2026-02-02
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/rightbar/Rightbar.tsx"
severity: user-facing
source: enriched
---

# fix: Rightbar focus issues

[#1281](https://github.com/macro-inc/macro/pull/1281), merged 2026-02-02.

## Symptom

Loading a channel could disrupt keyboard focus when the right sidebar loaded.

## Root cause

`Rightbar.tsx` could suspend through the root boundary, and its focus effects could call `returnFocus()` on initial render.

## Fix

The sidebar gets a local `Suspense` boundary. Its effects defer until the expanded or open state changes, so initial mounting does not trigger focus restoration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#26](https://github.com/macro-inc/macro/pull/26): added sidebar editor focus and return-focus behavior.
