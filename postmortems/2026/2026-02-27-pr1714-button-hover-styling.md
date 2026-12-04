---
pr: 1714
title: "fix: button hover styling"
date: 2026-02-27
area: "repo"
crates: []
paths:
  - "js/app/packages/ui/components/Button.tsx"
severity: user-facing
source: backfilled
---

# fix: button hover styling

[#1714](https://github.com/macro-inc/macro/pull/1714), merged 2026-02-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

I had changed Button component styling to use `enabled:hover` which broke our tailwind-merge class over-riding. Instead using `disabled:hover:` to get the behavior that we wanted.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
