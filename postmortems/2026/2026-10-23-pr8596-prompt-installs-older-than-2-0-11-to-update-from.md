---
pr: 8596
title: "fix(ios): prompt installs older than 2.0.11 to update from the App Store"
date: 2026-10-23
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/min-native-build.json"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(ios): prompt installs older than 2.0.11 to update from the App Store

[#8596](https://github.com/macro-inc/macro/pull/8596), merged 2026-10-23.

## Symptom

Installed iOS builds older than 2.0.11 did not show the App Store update prompt.

## Root cause

The bundle manifest used an iOS minimum build of 185, so later old builds received ordinary web bundle updates.

## Fix

Raise `ios` to 190 in `apps/web/min-native-build.json`. The update endpoint can require a native update for those builds.

## How it was found

Production update endpoint responses showed different results below and above the old floor.

## Prevention

No new regression test added.

## Prior art

None found.
