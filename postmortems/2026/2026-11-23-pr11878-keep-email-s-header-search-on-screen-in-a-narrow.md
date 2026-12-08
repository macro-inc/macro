---
pr: 11878
title: "fix(desktop): keep Email's header Search on screen in a narrow window"
date: 2026-11-23
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailControls.tsx"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/lib/core/signal/create-label-collapse.ts"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/fixtures/server.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(desktop): keep Email's header Search on screen in a narrow window

[#11878](https://github.com/macro-inc/macro/pull/11878), merged 2026-11-23.

## Symptom

At a 400-pixel desktop window width, the Email header clipped its Search button.

## Root cause

The tabs and view options exceeded the available space, and the shared layout check did not measure children through `display: contents` wrappers.

## Fix

Use `createLabelCollapse` to hide Email view options only when needed. Make its measurement and observation traverse boxless wrappers so the options return when the window widens.

## How it was found

The native smoke run measured the Search button beyond the header edge at 400 pixels.

## Prevention

`apps/web/tests/native/runner.ts` adds a smoke check for the narrow header and restoration on widening.

## Prior art

None found.
