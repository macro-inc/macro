---
pr: 4513
title: "fix: default sidebar to expanded for new desktop users"
date: 2026-07-06
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
severity: user-facing
source: backfilled
---

# fix: default sidebar to expanded for new desktop users

[#4513](https://github.com/macro-inc/macro/pull/4513), merged 2026-07-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

New users were seeing the icon-only collapsed ("slim") sidebar on first load. The persisted `sidebar-state` signal in `js/app/packages/app/component/Layout.tsx` initialized to `'slim'` on desktop, and `makePersisted` only uses that initial value when nothing is in localStorage yet — i.e., exactly the fresh-signup case.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
