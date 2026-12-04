---
pr: 12482
title: "fix(agent-screen): remove the hand-back note field"
date: 2026-11-30
area: "agent-screen"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-screen/browser-test/viewer.browser.e2e.ts"
  - "apps/web/src/features/agent-screen/browser-test/viewer.tsx"
  - "apps/web/src/features/agent-screen/components/hand-back-dialog.tsx"
  - "apps/web/src/features/agent-screen/views/agent-screen.test.tsx"
  - "apps/web/src/features/agent-screen/views/agent-screen.tsx"
  - "apps/web/src/features/agent-screen/views/mobile/agent-screen.tsx"
  - "apps/web/src/lib/i18n/locales/en/agent-screen.ts"
  - "docs/agent-guide/agent-screen.md"
  - "docs/design/agent-screen.md"
severity: user-facing
source: enriched
---

# fix(agent-screen): remove the hand-back note field

[#12482](https://github.com/macro-inc/macro/pull/12482), merged 2026-11-30.

## Symptom

The Hand back confirmation included an optional note field when the action only required confirmation.

## Root cause

_not recorded_

## Fix

Remove the note input from `hand-back-dialog.tsx` on desktop and phone. Submit a null note through the existing lease-aware hand-back action.

## How it was found

_not recorded_

## Prevention

Add keyboard, touch, cancel, and dispatch tests in `features/agent-screen/browser-test/viewer.browser.e2e.ts` and `views/agent-screen.test.tsx`.

## Prior art

None found.
