---
pr: 3099
title: "fix(email): prevent post-send and post-delete draft resurrection"
date: 2026-05-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: backfilled
---

# fix(email): prevent post-send and post-delete draft resurrection

[#3099](https://github.com/macro-inc/macro/pull/3099), merged 2026-05-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes two bugs in the thread-reply compose (`BaseInput.tsx`) where a stale draft-save timer fires after the user takes a terminal action, creating a zombie draft that conflicts with — or resurrects — the action just performed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
