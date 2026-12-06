---
pr: 9593
title: "fix(graphics): tolerate canvas node kinds from newer clients"
date: 2026-11-04
area: "graphics"
crates:
  - "graphics"
paths:
  - "packages/graphics/src/loro/README.md"
  - "packages/graphics/src/loro/scene-mapping.ts"
  - "packages/graphics/src/loro/schema.ts"
  - "packages/graphics/tests/loro-mirror.test.ts"
severity: user-facing
source: enriched
---

# fix(graphics): tolerate canvas node kinds from newer clients

[#9593](https://github.com/macro-inc/macro/pull/9593), merged 2026-11-04.

## Symptom

An older client could fail to open a canvas containing a newer node kind and risk losing that node on a save.

## Root cause

The Loro schema required known node kinds, and a projection that skipped a node would leave it out of the written scene.

## Fix

`loro/schema.ts` accepts nonempty kinds and object geometry. `scene-mapping.ts` validates known nodes, skips unfamiliar subtrees in projection, and preserves them when writing the scene.

## How it was found

_not recorded_

## Prevention

`packages/graphics/tests/loro-mirror.test.ts` covers opening and retaining newer node kinds.

## Prior art

None found.
