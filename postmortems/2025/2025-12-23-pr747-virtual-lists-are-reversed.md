---
pr: 747
title: "fix: Virtual lists are reversed"
date: 2025-12-23
area: "repo"
crates: []
paths:
  - "js/app/patches/virtua%400.48.1.patch"
severity: user-facing
source: enriched
---

# fix: Virtual lists are reversed

[#747](https://github.com/macro-inc/macro/pull/747), merged 2025-12-23.

## Symptom

Virtual lists rendered in reverse order when they should have rendered normally.

## Root cause

The scroll-direction probe in the `virtua` dependency patch treated offsets below one as negative, classifying zero as reversed.

## Fix

The patch under `js/app/patches/` tests whether the probed offset is strictly below zero. Zero now stays on the normal-direction path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
