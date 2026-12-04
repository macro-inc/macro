---
pr: 7340
title: "fix(website): allow same-origin framing so the homepage can embed /demo"
date: 2026-10-01
area: "website"
crates: []
paths:
  - "infra/stacks/website/index.ts"
severity: internal
source: backfilled
---

# fix(website): allow same-origin framing so the homepage can embed /demo

[#7340](https://github.com/macro-inc/macro/pull/7340), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- **`pulumi preview --stack macro-inc/dev`:** an in-place update to the `ResponseHeadersPolicy` (only `frameOption` and `contentSecurityPolicy` change), plus the usual 6 upload/invalidation commands.
- **Ran the workflow from this branch against dev:** [run 36932359445](https://github.com/macro-inc/macro/actions/runs/36932359445). `https://dev.macro.com/demo` now returns `x-frame-options: SAMEORIGIN` and `content-security-policy: frame-ancestors 'self'`.
- **Headless Chromium on `https://dev.macro.com/`:** the `/demo?embedded=true` frame loads and renders the sample workspace (Home, email thread, sidebar), with no framing errors in the console.
- `infra`: `biome ci --error-on-warnings` and `tsc` pass.

Prod picks this up with the next release, or a manual **Deploy Website** run.

## Prior art

_not recorded_
