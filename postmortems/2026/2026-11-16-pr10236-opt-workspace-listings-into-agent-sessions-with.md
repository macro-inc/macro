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
source: enriched
---

# fix(sdk): opt workspace listings into agent sessions with the unit literal

[#10236](https://github.com/macro-inc/macro/pull/10236), merged 2026-11-16.

## Symptom

Default SDK workspace listings that included agent sessions returned HTTP 422.

## Root cause

`WorkspaceQuery` serialized `AgentSessionLiteral::Include` as an object even though the server expected a unit value.

## Fix

Send the unit literal `inc` from `entities/workspace/query.ts`. The default request can now deserialize on the server.

## How it was found

_not recorded_

## Prevention

`packages/sdk/src/entities/workspace/query.test.ts` and `packages/sdk/tests/workspace.test.ts` assert the unit literal in the request.

## Prior art

None found.
