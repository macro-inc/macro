---
pr: 4359
title: "fix: toasts appearing under settings"
date: 2026-06-29
area: "repo"
crates: []
paths:
  - "js/app/packages/app/index.css"
severity: user-facing
source: enriched
---

# fix: toasts appearing under settings

[#4359](https://github.com/macro-inc/macro/pull/4359), merged 2026-06-29.

## Symptom

Toasts were hidden behind full-screen Settings.

## Root cause

`z-toast-region` still came from the legacy scale at `29` while the modal used the theme scale at `110`. Full-screen Settings covered the entire viewport.

## Fix

Add `--z-index-toast-region: 250` to the theme in `js/app/packages/app/index.css`. The body-portaled toast region now stacks above the modal.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
