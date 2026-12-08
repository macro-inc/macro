---
pr: 13067
title: "fix(desktop): keep Home's mode names whole in narrow windows"
date: 2026-12-02
area: "desktop"
crates:
  - "teammate"
  - "web"
paths:
  - "apps/web/src/components/ui/components/Tabs.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/runner.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/run.test.ts"
  - "packages/teammate/capabilities/git/index.ts"
  - "packages/teammate/capabilities/telemetry/index.ts"
severity: user-facing
source: enriched
---

# fix(desktop): keep Home's mode names whole in narrow windows

[#13067](https://github.com/macro-inc/macro/pull/13067), merged 2026-12-02.

## Symptom

Home's Auto, Chat, and Code mode labels could truncate to initials in a narrow desktop
window.

## Root cause

The equal-width options reserved 52px for their icon and padding even as the switch
narrowed.

## Fix

`apps/web/src/components/ui/components/Tabs.tsx` lets the mode selector style its icon
container. Narrow options hide the icon and reduce horizontal padding so the label fits.

## How it was found

The native smoke regression measured clipped labels at widths down to 320px.

## Prevention

`apps/web/tests/native/runner.ts` and `driver.ts` verify full labels at 420, 400, 360,
and 320px and after restoring the window.

## Prior art

None found.
