---
pr: 221
title: "fix restore focus issue on createControlledOpenSignal"
date: 2025-11-19
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/util/createControlledOpenSignal.ts"
severity: user-facing
source: enriched
---

# fix restore focus issue on createControlledOpenSignal

[#221](https://github.com/macro-inc/macro/pull/221), merged 2025-11-19.

## Symptom

Closing a controlled menu could restore focus to the wrong element.

## Root cause

In `createControlledOpenSignal.ts`, `customSetter` read `document.activeElement` after invoking `setCreateMenuOpen`. That order could capture focus after the open-state change.

## Fix

`customSetter` snapshots the active element before updating the open signal. When the result is open, it saves that snapshot as the element to restore.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#26](https://github.com/macro-inc/macro/pull/26): Earlier focus fixes for composers and big chat touched the same controlled-open helper.
