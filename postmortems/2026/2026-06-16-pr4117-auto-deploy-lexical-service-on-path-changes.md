---
pr: 4117
title: "fix(ci): auto deploy lexical service on path changes"
date: 2026-06-16
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-lexical-service.yml"
severity: ci
source: enriched
---

# fix(ci): auto deploy lexical service on path changes

[#4117](https://github.com/macro-inc/macro/pull/4117), merged 2026-06-16.

## Symptom

Lexical service changes merged to main did not trigger a deploy automatically.

## Root cause

`.github/workflows/deploy-lexical-service.yml` accepted only a manual environment selection.

## Fix

The workflow triggers on main pushes affecting the lexical service, its dependencies, or the workflow file. Pushes use a development and production matrix, while manual dispatch selects one environment.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4110](https://github.com/macro-inc/macro/pull/4110): moved the lexical deployment workflow to manual dispatch.
- [#4114](https://github.com/macro-inc/macro/pull/4114): fixed bundling for the same deploy.
