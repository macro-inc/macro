---
pr: 42
title: "fix(ci): use bunx vitest, and upgrade bun to 1.3.0"
date: 2025-11-11
area: "ci"
crates: []
paths:
  - ".github/workflows/web-app-check-main.yml"
  - "js/app/bun.lock"
  - "js/app/package.json"
severity: ci
source: enriched
---

# fix(ci): use bunx vitest, and upgrade bun to 1.3.0

[#42](https://github.com/macro-inc/macro/pull/42), merged 2025-11-11.

## Symptom

The web app CI test step ran into a module-resolution issue with Bun 1.3.2.

## Root cause

The Test step in `.github/workflows/web-app-check-main.yml` invoked Vitest through the package script with `bun run test`. The PR body attributes the failure to module resolution on that path.

## Fix

The workflow invokes `bunx vitest` from `js/app`, bypassing the package script. The diff also adds a dependency named `1.3.0` in `js/app/package.json` and changes the lockfile.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
