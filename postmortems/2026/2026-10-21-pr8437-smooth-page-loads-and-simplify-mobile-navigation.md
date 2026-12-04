---
pr: 8437
title: "fix(marketing): smooth page loads and simplify mobile navigation"
date: 2026-10-21
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/src/app/main/App.tsx"
  - "apps/marketing/src/app/main/index.test.tsx"
  - "apps/marketing/src/app/main/index.tsx"
  - "apps/marketing/src/features/marketing/components/SiteHeader.test.tsx"
  - "apps/marketing/src/features/marketing/components/SiteHeader.tsx"
  - "apps/marketing/src/features/marketing/components/site-navigation.css"
  - "apps/marketing/src/features/setup/cream-preview.css"
  - "docs/agent-guide/README.md"
severity: user-facing
source: enriched
---

# fix(marketing): smooth page loads and simplify mobile navigation

[#8437](https://github.com/macro-inc/macro/pull/8437), merged 2026-10-21.

## Symptom

Cold visits to marketing product pages could briefly show only the header. Mobile showed a redundant menu caret.

## Root cause

A lazy route replaced the prerendered body before its code and styles were available. The mobile header rendered two menu affordances.

## Fix

Keep prerendered content until the requested product route and styles are ready. Use one hamburger on mobile and adjust the light hero styling.

## How it was found

_not recorded_

## Prevention

Cover delayed route loading in `apps/marketing/src/app/main/index.test.tsx` and menu behavior in `SiteHeader.test.tsx`.

## Prior art

None found.
