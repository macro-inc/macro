---
pr: 5783
title: "fix(mobile): resilient solution for drawer height"
date: 2026-08-21
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/features/auth/mobile-onboarding/OnboardingInbox.tsx"
  - "apps/web/src/features/block-calendar/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/channel/Mobile/ActionDrawer.tsx"
  - "apps/web/src/features/next-soup/soup-view/SoupEntityActionDrawer.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PasteNode.tsx"
severity: user-facing
source: backfilled
---

# fix(mobile): resilient solution for drawer height

[#5783](https://github.com/macro-inc/macro/pull/5783), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Introduces `MobileDrawer.ScrollBody` as a pre-built mobile drawer component to handle scrolling content, with the correct (and somewhat non-intuitive) `flex-auto` that keeps the height from collapsing, so that callers do not have to each implement their own scrolling solution.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
