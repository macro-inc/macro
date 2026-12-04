---
pr: 7849
title: "fix(agents): bundle transcript fold worker explicitly"
date: 2026-10-09
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/scripts/agent-fold-packaging.test.ts"
  - "apps/web/src/lib/core/agent-fold/client.test.ts"
  - "apps/web/src/lib/core/agent-fold/client.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): bundle transcript fold worker explicitly

[#7849](https://github.com/macro-inc/macro/pull/7849), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Agent sessions fail to render because the fold worker is shipped as raw TypeScript inside a `data:video/mp2t` URL. The deployed source map confirms that #7817 moved `new URL('./fold.worker.ts', import.meta.url)` out of `new Worker(...)`, which prevents Vite's worker transform from recognizing it.

Use an explicit `?worker&url` import so Vite bundles the worker while retaining its emitted URL for error reporting. Worker construction remains lazy for iOS. Remove the unsupported claim that an empty startup error necessarily means an outdated tab.

Adds a production-build regression test using the app's Vite configuration and real worker entry (with only the WASM loader stubbed). It fails with the original URL construction and passes with the fix. Updates the browser agent guide with production packaging checks.

Validation:
- `bun run test --project core src/lib/core/agent-fold`: 12 tests passed.
- `bun run test --project scripts scripts/agent-fold-packaging.test.ts`: passed; confirmed it fails with the original construction.
- `just check`: passed (existing warn-only promise chaining warning in `closeSession`).
- Built the production client/worker with real prebuilt WASM and exercised it in Chromium through a Herdr-hosted Vite preview: import creates no worker; preload, snapshot, read, streamed message update, and close succeed using a hashed `.js` worker.
- Full `bun run check` reaches TypeScript but fails on unrelated forms/collaboration, spreadsheet, and Lexical errors outside the changed files.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/agent-fold-packaging.test.ts`
- `apps/web/src/lib/core/agent-fold/client.test.ts`

## Prior art

_not recorded_
