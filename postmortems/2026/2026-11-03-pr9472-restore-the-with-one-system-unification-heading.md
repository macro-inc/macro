---
pr: 9472
title: "fix(website): restore the \"with one system\" unification heading"
date: 2026-11-03
area: "website"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/src/features/marketing/components/HomepageUnification.tsx"
severity: user-facing
source: enriched
---

# fix(website): restore the "with one system" unification heading

[#9472](https://github.com/macro-inc/macro/pull/9472), merged 2026-11-03.

## Symptom

The homepage unification heading had switched to the product name where it previously described one system.

## Root cause

`HomepageUnification.tsx` rendered the updated copy with an unstyled prefix span.

## Fix

The component restores the heading's wording and removes the extra span. The marketing README describes the restored copy.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
