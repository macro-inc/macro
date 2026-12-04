---
pr: 3181
title: "fix(iac): deny deployment if localPath does not contain files"
date: 2026-05-11
area: "iac"
crates: []
paths:
  - "infra/bun.lock"
  - "infra/packages/utils/package.json"
  - "infra/packages/utils/src/index.ts"
  - "infra/packages/utils/tsconfig.json"
  - "infra/stacks/web-app/index.ts"
severity: internal
source: enriched
---

# fix(iac): deny deployment if localPath does not contain files

[#3181](https://github.com/macro-inc/macro/pull/3181), merged 2026-05-11.

## Symptom

A web app deployment could proceed with missing or empty local build output.

## Root cause

`infra/stacks/web-app/index.ts` did not verify that `localPath` contained build artifacts before deployment.

## Fix

Add `hasItems` in `infra/packages/utils/src/index.ts` to check whether a path exists and contains entries. Throw before web app deployment when the output check fails.

## How it was found

_not recorded_

## Prevention

`infra/stacks/web-app/index.ts` requires a nonempty output directory before deploying.

## Prior art

- [#3180](https://github.com/macro-inc/macro/pull/3180): Addressed the web app archive deployment that uses this output.
