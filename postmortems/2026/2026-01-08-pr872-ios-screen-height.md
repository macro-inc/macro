---
pr: 872
title: "fix: ios screen height"
date: 2026-01-08
area: "repo"
crates: []
paths:
  - "js/app/packages/app/index.html"
severity: user-facing
source: enriched
---

# fix: ios screen height

[#872](https://github.com/macro-inc/macro/pull/872), merged 2026-01-08.

## Symptom

The app root used the wrong viewport height on iOS.

## Root cause

The root element in `js/app/packages/app/index.html` applied `h-dvh` on touch devices.

## Fix

The root adds `touch:h-screen` to use screen-height sizing on touch devices. It retains `h-dvh` as the base style.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
