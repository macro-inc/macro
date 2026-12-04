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
source: enriched
---

# fix(website): break the desktop homepage subhead after connected

[#12035](https://github.com/macro-inc/macro/pull/12035), merged 2026-11-24.

## Symptom

The desktop homepage subheading could occupy one long line.

## Root cause

`Homepage.tsx` left the break position to natural wrapping.

## Fix

The desktop subheading inserts a line break after “connected.” `apps/marketing/README.md` documents the two-line layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
