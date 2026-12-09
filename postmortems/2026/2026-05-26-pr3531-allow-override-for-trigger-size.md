---
pr: 3531
title: "fix(dropdown): allow override for trigger size"
date: 2026-05-26
area: "dropdown"
crates: []
paths:
  - "js/app/packages/ui/components/Dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(dropdown): allow override for trigger size

[#3531](https://github.com/macro-inc/macro/pull/3531), merged 2026-05-26.

## Symptom

Dropdown triggers stayed small when a caller requested another size.

## Root cause

In `ui/components/Dropdown.tsx`, `DropdownTrigger` applied `size="sm"` after spreading caller props.

## Fix

Move the caller props after the default size. An explicit size now overrides the default.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3463](https://github.com/macro-inc/macro/pull/3463): Earlier migration to the shared dropdown component whose trigger is changed here.
