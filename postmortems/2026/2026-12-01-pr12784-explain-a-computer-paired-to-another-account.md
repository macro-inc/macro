---
pr: 12784
title: "fix(local-runtime): explain a computer paired to another account instead of Forbidden"
date: 2026-12-01
area: "local-runtime"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/local-runtime/browser-test/fixture.tsx"
  - "apps/web/src/features/local-runtime/browser-test/setup.browser.e2e.ts"
  - "apps/web/src/features/local-runtime/core/setup.ts"
  - "apps/web/src/features/local-runtime/primitives/local-runtime-setup.test.ts"
  - "apps/web/src/features/local-runtime/primitives/local-runtime-setup.ts"
  - "apps/web/src/features/local-runtime/queries/setup-capabilities.ts"
  - "apps/web/src/features/local-runtime/views/local-runtime-setup-panel.test.tsx"
  - "apps/web/src/features/local-runtime/views/local-runtime-setup-panel.tsx"
  - "apps/web/src/lib/i18n/locales/en/local-runtime.ts"
  - "apps/web/src/lib/queries/harnesses/harnesses.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(local-runtime): explain a computer paired to another account instead of Forbidden

[#12784](https://github.com/macro-inc/macro/pull/12784), merged 2026-12-01.

## Symptom

Desktop local runtime setup could spin and report Forbidden when the computer was already paired to another account.

## Root cause

The bundled daemon reused its existing pairing, and setup attempted model loading without checking whether the runtime belonged to the signed-in user's accessible runtimes.

## Fix

`local-runtime-setup.ts` checks runtime access before setup and stops retrying a forbidden model read. `setup-capabilities.ts` supplies the authorized runtime lookup, and the setup view explains the other-account state.

## How it was found

A setup screenshot showed a long pending state ending in Forbidden, and runtime logs showed the earlier pairing reconnecting.

## Prevention

`local-runtime-setup.test.ts`, `local-runtime-setup-panel.test.tsx`, and `browser-test/setup.browser.e2e.ts` cover the other-account setup outcome.

## Prior art

None found.
