---
pr: 949
title: "fix(lexical-service): keep css-tree out of the server bundle so it starts again"
date: 2026-12-11
area: "lexical-service"
crates:
  - "lexical_service"
  - "email-renderer"
paths:
  - "postmortems/2026/2026-12-11-pr949-keep-css-tree-out-of-the-server-bundle-so-it-starts-again.md"
  - "packages/email-renderer/README.md"
  - "packages/email-renderer/package.json"
  - "services/lexical_service/AGENTS.md"
  - "services/lexical_service/src/lib/text-mask/email-html.ts"
severity: user-facing
source: written
---

# fix(lexical-service): keep css-tree out of the server bundle so it starts again

[#949](https://github.com/macro-inc/macro-internal/pull/949), opened 2026-12-11.

## Symptom

Message translations failed with `translation_preparation_unavailable`: agent-harness-service's `lexical.text_mask` call got `404 Not Found` from `/lexical/text/mask`. Every new lexical-service task exited on boot with `Cannot find module '../data/patch.json' from '/app/server.bundle.js'`. Dev crash-looped on each deploy, and both prod releases rolled back to the build from before the route existed.

## Root cause

The text masking routes imported signature detection from `@macro-inc/email-renderer`'s root entry. That entry re-exports the CSS sanitizer, which pulls in `css-tree` 2.3.1. `css-tree` loads `../data/patch.json` and `../package.json` through `createRequire(import.meta.url)`, relative to its own module. Inside the single-file Bun bundle those paths no longer exist. The image built and the deploy job passed, because deploys don't wait for ECS (`continueBeforeSteadyState`) and the circuit breaker's rollback fails nothing.

## Fix

`@macro-inc/email-renderer` gains a `./signature` entry point for `src/core/signature.ts`, which has no imports. lexical-service imports from it, so `css-tree` is no longer in the bundle.

## How it was found

Translation 404s in Datadog traces, then boot crash logs from the new prod and dev task families, reproduced by building the image and running the bundle.

## Prevention

No regression test. A boot smoke test was tried and dropped in favour of monitoring, which comes in a separate infra PR: an alert on failed and rolled-back ECS deployments, error-rate monitors on translation and text masking, lexical-service stderr filed as errors, and a `version` tag on its logs. The service guide says to import narrow entry points into the bundle.

## Prior art

- [#4114](https://github.com/macro-inc/macro/pull/4114): an earlier lexical bundling break, a CRDT package entry that didn't bundle for WASM.
- [#4117](https://github.com/macro-inc/macro/pull/4117): lexical-service deploys on path changes; `.github/services-config.json` still omits `packages/email-renderer/**`.
