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
source: backfilled
---

# fix(graphics): tolerate canvas node kinds from newer clients

[#9593](https://github.com/macro-inc/macro/pull/9593), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

The canvas scene schema rejects any node kind the client does not know. One
node of a new kind makes the whole canvas fail to open for older clients, and
an edit from a client that skipped the node would delete it. New canvas node
kinds need deployed clients to tolerate them before any client can create them.

## Fix

Kinds are open in the Loro schema. Projection skips a kind it cannot read, with
its subtree. Writing the scene back re-inserts those nodes untouched, after the
sibling that preceded them.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/graphics/tests/loro-mirror.test.ts`

## Prior art

_not recorded_
