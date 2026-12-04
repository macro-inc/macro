---
pr: 8499
title: "fix(home): open the integrations settings tab"
date: 2026-10-21
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeSetupPromotion.test.tsx"
  - "apps/web/src/features/home/components/HomeSetupPromotion.tsx"
severity: user-facing
source: enriched
---

# fix(home): open the integrations settings tab

[#8499](https://github.com/macro-inc/macro/pull/8499), merged 2026-10-21.

## Symptom

The Home setup promotion broke the web TypeScript check.

## Root cause

`HomeSetupPromotion.tsx` passed the removed `Connections` tab ID to `openSettings`.

## Fix

The promotion opens the `Connected` tab, which displays Integrations. Its comment describes the current tab.

## How it was found

The stale tab ID surfaced in the web TypeScript check.

## Prevention

`apps/web/src/features/home/components/HomeSetupPromotion.test.tsx` expects the promotion to open `Connected` and `Team`.

## Prior art

None found.
