---
pr: 9490
title: "fix(local): give just stack bundles the same local-only flags as run_local"
date: 2026-11-03
area: "local"
crates:
  - "web"
paths:
  - ".agents/skills/feature-flags/SKILL.md"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/vite-env.d.ts"
  - "docs/development/running-locally.md"
  - "tooling/xtask/crates/xtask_local/src/local/frontend.rs"
severity: user-facing
source: backfilled
---

# fix(local): give just stack bundles the same local-only flags as run_local

[#9490](https://github.com/macro-inc/macro/pull/9490), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

On a headless `just stack`, features that are on by default locally were off. Databases didn't appear in Drive or search, and database links showed a 404. `just run_local` didn't have the problem.

`LOCAL_ONLY` was `!!import.meta.hot`, which is true only under the Vite dev server. `just stack` serves a built bundle, where `import.meta.hot` is undefined. So flags defaulted to `LOCAL_ONLY || undefined` fell through to PostHog, which local builds don't load. Local debug routes and tools gated on `LOCAL_ONLY` were missing too.

## Fix

- The stack's frontend build (`xtask_local` `build_static`) sets `VITE_LOCAL_ONLY=true`.
- `LOCAL_ONLY` is true under hot reload or in a bundle with `VITE_LOCAL_ONLY=true`. The variable is declared in `vite-env.d.ts`.
- Test builds keep their current behaviour. Playwright, native and functional builds also set `VITE_LOCAL_SERVERS` / `VITE_LOCAL_BACKEND_ORIGIN`, so those weren't used as the signal.
- `docs/development/running-locally.md` (headless mode) and the feature-flags skill say stack bundles count as local.

Created with Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
