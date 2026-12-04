---
pr: 11374
title: "fix(sidebar-promotion): stack promo actions when both labels do not fit"
date: 2026-11-18
area: "sidebar-promotion"
crates:
  - "web"
paths:
  - "apps/web/src/features/sidebar-promotion/browser-test/promotions.browser.e2e.ts"
  - "apps/web/src/features/sidebar-promotion/browser-test/promotions.tsx"
  - "apps/web/src/features/sidebar-promotion/components/promo-card.tsx"
severity: user-facing
source: backfilled
---

# fix(sidebar-promotion): stack promo actions when both labels do not fit

[#11374](https://github.com/macro-inc/macro/pull/11374), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

In the Home sidebar's setup card, the "Connect tools" and "Invite team" labels spilled out of their buttons.

## Fix

The actions were `flex-1 min-w-0`, so they shrank below their nowrap labels; the row now wraps and drops `min-w-0`, so the buttons split it equally when both fit and stack when they don't. The browser fixture now loads the app's Inter font so it measures real widths.

## How it was found

_not recorded_

## Prevention

Added a browser regression to `promotions.browser.e2e.ts`: every action label stays inside its button and card at 256px and 200px. The whole suite passes locally with Inter, including the existing two-line pitch check, which fails without the font. Macro agent session: https://macro.com/app/agent/9267c486-f495-5203-acb1-7d10109909e4

## Prior art

_not recorded_
