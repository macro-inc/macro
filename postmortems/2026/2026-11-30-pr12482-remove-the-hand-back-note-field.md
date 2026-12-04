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
source: backfilled
---

# fix(agent-screen): remove the hand-back note field

[#12482](https://github.com/macro-inc/macro/pull/12482), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Handing an agent teammate its screen back only needs a confirmation.

## Fix

- Keep the **Hand back** button, confirmation title and description, and Cancel on desktop and phone. Remove the optional note field.
- Confirm with a null note through the existing lease-aware hand-back path. Continue to accept the existing wire format for other clients.
- Cover confirmation by keyboard and touch, cancel and Escape without releasing the lease, and exact null-note dispatch from the current or another tab. Update the [agent screen guide](docs/agent-guide/agent-screen.md#taking-over) and design notes.

The local fixture reproduced the flow in Chromium on desktop and phone in both themes. All 223 Agent Screen and localization tests passed, and the full Web check and `just check` passed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-screen/browser-test/viewer.browser.e2e.ts`
- `apps/web/src/features/agent-screen/browser-test/viewer.tsx`
- `apps/web/src/features/agent-screen/views/agent-screen.test.tsx`

## Prior art

_not recorded_
