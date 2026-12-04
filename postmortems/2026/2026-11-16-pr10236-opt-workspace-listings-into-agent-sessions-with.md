---
pr: 10236
title: "fix(sdk): opt workspace listings into agent sessions with the unit literal"
date: 2026-11-16
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/src/entities/workspace/query.test.ts"
  - "packages/sdk/src/entities/workspace/query.ts"
  - "packages/sdk/tests/workspace.test.ts"
severity: user-facing
source: backfilled
---

# fix(sdk): opt workspace listings into agent sessions with the unit literal

[#10236](https://github.com/macro-inc/macro/pull/10236), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

The server's `AgentSessionLiteral::Include` is a unit variant whose wire form is the bare string `"inc"`. The SDK sent `{ l: { inc: true } }` instead, which the server can't deserialize, so workspace listings that include agent sessions failed with 422. Agent sessions are included by default, so this broke every default `WorkspaceQuery` listing from the SDK. The web app compiles the same filter as a unit literal and was unaffected.

## Fix

- `packages/sdk/src/entities/workspace/query.ts`: send `{ l: 'inc' }`, with a unit test of the body it builds.
- `packages/sdk/tests/workspace.test.ts`: the existing tests asserted the broken body; they now expect the unit literal.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/src/entities/workspace/query.test.ts`
- `packages/sdk/tests/workspace.test.ts`

## Prior art

_not recorded_
