---
pr: 8457
title: "fix(marketing): prevent desktop demo flashing on mobile startup"
date: 2026-10-21
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/features/marketing/components/HomepageOpenSource.tsx"
  - "apps/marketing/src/features/marketing/components/homepage-open-source.css"
severity: user-facing
source: backfilled
---

# fix(marketing): prevent desktop demo flashing on mobile startup

[#8457](https://github.com/macro-inc/macro/pull/8457), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

On phones, the prerendered homepage briefly showed the desktop inbox demo before hydration replaced it with the mobile layout.

## Fix

- Apply the existing 800px desktop-demo breakpoint in CSS before JavaScript runs.
- Preserve the existing desktop demo and mobile story.
- Check visibility before and after hydration in the production browser smoke test and document the breakpoint.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
