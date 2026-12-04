---
pr: 1186
title: "fix(dpt): include in vite deps document-processing-types"
date: 2026-01-26
area: "dpt"
crates: []
paths:
  - "js/app/packages/app/vite.base.ts"
severity: user-facing
source: enriched
---

# fix(dpt): include in vite deps document-processing-types

[#1186](https://github.com/macro-inc/macro/pull/1186), merged 2026-01-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`createAppViteConfig` in `js/app/packages/app/vite.base.ts` adds the document-processing types package to the dependency optimization list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
