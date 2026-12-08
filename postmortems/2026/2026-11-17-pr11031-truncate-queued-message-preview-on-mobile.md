---
pr: 11031
title: "fix(agent): truncate queued message preview on mobile"
date: 2026-11-17
area: "agent"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/browser-test/README.md"
  - "apps/web/src/features/block-agent/browser-test/queued.browser.e2e.ts"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.tsx"
severity: user-facing
source: enriched
---

# fix(agent): truncate queued message preview on mobile

[#11031](https://github.com/macro-inc/macro/pull/11031), merged 2026-11-17.

## Symptom

Long queued agent message previews ran under the Queued, Steer, and remove controls.

## Root cause

The tooltip trigger in `QueuedPrompts.tsx` used inline flex and expanded to the intrinsic text width, preventing ellipsis truncation.

## Fix

The trigger uses a full-width flex box constrained to its row. The text can truncate before the controls.

## How it was found

A phone-sized browser fixture measured the preview extending well past the card's right edge.

## Prevention

`apps/web/src/features/block-agent/browser-test/queued.browser.e2e.ts` checks ellipsis and control clearance on desktop and phone.

## Prior art

- [#6955](https://github.com/macro-inc/macro/pull/6955): Introduced compact queued prompt previews.
