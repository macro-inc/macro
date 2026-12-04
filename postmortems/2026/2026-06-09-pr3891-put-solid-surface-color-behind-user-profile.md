---
pr: 3891
title: "fix: put solid surface color behind user profile pictures"
date: 2026-06-09
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/UserIcon.tsx"
severity: user-facing
source: enriched
---

# fix: put solid surface color behind user profile pictures

[#3891](https://github.com/macro-inc/macro/pull/3891), merged 2026-06-09.

## Symptom

Transparent regions of a profile picture showed overlapping content behind the avatar.

## Root cause

The avatar's `has-[img]:bg-transparent` class removed the root fill when an image was present.

## Fix

Add `bg-surface` to the image in `ProfileImage` in `UserIcon.tsx`. The circular avatar clips the solid fill to the image area.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
