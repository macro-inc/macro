---
pr: 423
title: "fix: channel going blank when viewing settings modal"
date: 2025-12-02
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/settings/Settings.tsx"
severity: user-facing
source: enriched
---

# fix: channel going blank when viewing settings modal

[#423](https://github.com/macro-inc/macro/pull/423), merged 2025-12-02.

## Symptom

A channel could go blank while the settings modal was open.

## Root cause

The `Account` panel in `Settings.tsx` had no local suspense boundary to contain its loading state.

## Fix

Wrap `Account` in `Suspense` in `Settings.tsx`. The settings panel now contains its own suspended rendering.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
