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
source: enriched
---

# fix(mobile): resilient solution for drawer height

[#5783](https://github.com/macro-inc/macro/pull/5783), merged 2026-08-21.

## Symptom

Scrollable mobile drawer content could collapse vertically.

## Root cause

Drawer callers supplied their own scroll body sizing, and the content height needed flex sizing that could grow and shrink.

## Fix

Add `MobileDrawer.ScrollBody` with `flex-auto` and move safe-area padding to that scrolling body when present. Let a taller target height raise the default maximum.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
