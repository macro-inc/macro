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
source: backfilled
---

# fix(local-runtime): explain a computer paired to another account instead of Forbidden

[#12784](https://github.com/macro-inc/macro/pull/12784), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a23229-6ae0-75bc-ad6e-234625f7aae5

Macro agent session: https://macro.com/app/agent/3c2b64b9-efc5-58e2-b5dc-c0a8ae7063fb

## Fix

Desktop local runtime setup now checks that the running daemon's runtime is among the signed-in user's runtimes before touching it, and if not stops at once with a translated explanation; a refused (403) model load is no longer retried.

## How it was found

_not recorded_

## Prevention

- New unit tests: a runtime the user can't use ends in the new state with no permission change, model load or agent create; a 403 model load is tried once.
- Not in scope: re-pairing this computer to the signed-in account from the app (one computer serving several accounts needs per-account macrod profiles).
- New browser regression (`?scenario=other-account` in the local-runtime suite): the explanation shows under "Create your agent" with no Try again; the whole suite passes (6/6).
- `bun run type-check`, `just check`, `vitest src/features/local-runtime` pass.
- Screenshots of the new state from the browser fixture:

## Prior art

_not recorded_
