---
pr: 6815
title: "fix: suspense potentially causing mobile blanking issue"
date: 2026-09-22
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/ContentLoading.tsx"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/components/app/split-layout/components/PopoverSplitRenderer.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/mobile/MobileSplitContainer.tsx"
  - "apps/web/src/features/block-email/component/Block.tsx"
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.tsx"
  - "apps/web/src/routes/Root.tsx"
  - "apps/web/tauri/Cargo.lock"
severity: user-facing
source: enriched
---

# fix: suspense potentially causing mobile blanking issue

[#6815](https://github.com/macro-inc/macro/pull/6815), merged 2026-09-22.

## Symptom

A mobile route or email thread could display a blank surface while loading.

## Root cause

Several nested Suspense boundaries in the mobile split and email paths had no fallback. Route content could also suspend outside a boundary local to the app shell.

## Fix

Add `ContentLoading.tsx` and render it from the route, split, popover, and email boundaries. Keep route loading within `Layout.tsx` so navigation chrome can stay visible.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
