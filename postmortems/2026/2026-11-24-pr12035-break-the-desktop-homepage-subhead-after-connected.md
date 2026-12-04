---
pr: 12035
title: "fix(website): break the desktop homepage subhead after connected"
date: 2026-11-24
area: "website"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/src/features/setup/Homepage.tsx"
severity: user-facing
source: backfilled
---

# fix(website): break the desktop homepage subhead after connected

[#12035](https://github.com/macro-inc/macro/pull/12035), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

The desktop homepage subheading can wrap onto one long line.

## Fix

Give the desktop subheading a fixed break after “connected” and document the two-line layout.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
