---
pr: 4933
title: "fix(just): failing check"
date: 2026-07-17
area: "just"
crates: []
paths:
  - "tooling/just/check.just"
severity: internal
source: enriched
---

# fix(just): failing check

[#4933](https://github.com/macro-inc/macro/pull/4933), merged 2026-07-17.

## Symptom

A repository check failed after it ran from the wrong directory.

## Root cause

The recipe in `tooling/just/check.just` moved two levels above `justfile_directory()` before running the check.

## Fix

`check.just` uses `justfile_directory()` directly. The check runs from the configured justfile directory.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
