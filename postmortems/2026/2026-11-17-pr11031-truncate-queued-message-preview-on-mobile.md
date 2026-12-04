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
source: backfilled
---

# fix(agent): truncate queued message preview on mobile

[#11031](https://github.com/macro-inc/macro/pull/11031), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a1e7ce-7f1f-79ee-8cf2-ae30ce75c849 (MACRO-5755). Macro agent session: https://macro.com/app/agent/17a67d24-9506-52d3-b2ba-742c3d6e2c5e

Long queued messages in the agent composer ran under the row's controls on mobile instead of ending in an ellipsis.

## Fix

The preview's tooltip trigger was `inline-flex`, so it sized to the unbroken preview text and `truncate` never applied; it is now a full-width flex box.

## How it was found

_not recorded_

## Prevention

Added a desktop/phone check to `queued.browser.e2e.ts` (preview ends before the Queued label and is ellipsized); it failed before the fix and the whole queued suite passes after.

Phone width (iPhone 13), from the fixture. Before: previews run under Queued / Steer / remove.



After: each preview ends in an ellipsis before the controls.

## Prior art

_not recorded_
