---
pr: 261
title: "fix(web): stop the changed-files tests from always running 462 files"
date: 2026-12-08
area: "web"
crates:
  - "web"
paths:
  - "apps/web/scripts/sandboxed-frame-bundle.ts"
  - "apps/web/vitest.config.ts"
  - "apps/web/src/lib/core/vitest.config.ts"
  - "apps/web/src/lib/queries/vitest.config.ts"
  - "apps/web/src/features/notifications/vitest.config.ts"
  - "apps/web/src/features/scheduling/vitest.config.ts"
severity: ci
source: written
---

# fix(web): stop the changed-files tests from always running 462 files

[#261](https://github.com/macro-inc/macro-internal/pull/261), moved from
[macro-inc/macro#14823](https://github.com/macro-inc/macro/pull/14823).

## Symptom

`Web App / Test (changed files)` selected at least 455 test files (462 by the
time of the fix) on every pull request, including ones where no changed file
is imported by any test.

## Root cause

`vnc-frame/frame-code.ts` imports `virtual:sandboxed-frame/...`, which only the
`sandboxedFrameBundle` plugin serves, and only the app's Vite config registered
it. While Vitest selected tests, Vite's import analysis failed on the
unresolved import and Vitest recorded `frame-code.ts` as failed to load.
`vitest --changed` treats a module that failed to load as changed, so every
test that reaches it was always selected.

## Fix

`sandboxedFrameBundleForTests()` registers the plugin in the Vitest configs
that can reach `frame-code.ts`: the four per-area configs that most projects
extend, and the standalone projects with their own plugin lists. With no
changed files, Vitest now selects 0 test files (it selected 462). Over 30 recent
pull requests, the total falls 24%.

## How it was found

While measuring the job's selection over 30 recent pull requests, the same
455-file set appeared in every run. Vitest's selection API, run locally,
showed `frame-code.ts` as a failed module.

## Prevention

FE-81 already requires test Vite configs to preserve the app's module graph,
but only as prose, and this is its second miss. The plugin's test setup now
lives in one helper. A check that every Vite or Vitest config that reaches the
import registers the plugin, or a CI assertion that an empty change selects no
tests, is left as a follow-up in the PR.

## Prior art

- [#14110](https://github.com/macro-inc/macro/pull/14110): the compose browser
  fixture's Vite config also lacked this plugin, which caused flaky reloads.
- [#11785](https://github.com/macro-inc/macro/pull/11785): added the virtual
  module and its plugin to the app's Vite config only.
- [#14310](https://github.com/macro-inc/macro/pull/14310): added the
  changed-files job, which exposed the failure as over-selection.
