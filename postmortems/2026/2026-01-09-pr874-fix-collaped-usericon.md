---
pr: 874
title: "fix(core): fix collaped UserIcon"
date: 2026-01-09
area: "core"
crates: []
paths:
  - "js/app/packages/core/component/UserIcon.tsx"
severity: user-facing
source: enriched
---

# fix(core): fix collaped UserIcon

[#874](https://github.com/macro-inc/macro/pull/874), merged 2026-01-09.

## Symptom

The user icon could collapse.

## Root cause

The affected branch in `UserIcon.tsx` lacked the icon container sizing class.

## Fix

`UserIcon` applies `sizeClasses().container` to the affected branch so it takes the configured dimensions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
