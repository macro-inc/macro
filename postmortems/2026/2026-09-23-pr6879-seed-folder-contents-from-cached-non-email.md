---
pr: 6879
title: "fix(drive): seed folder contents from cached non-email membership"
date: 2026-09-23
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/queries/drive-data-source.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "apps/web/src/lib/queries/soup/items.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(drive): seed folder contents from cached non-email membership

[#6879](https://github.com/macro-inc/macro/pull/6879), merged 2026-09-23.

## Symptom

A folder could wait for its server response before showing entries already available in the local index.

## Root cause

The mixed folder query included server-only email entries, so indexed non-email members lacked a path to seed the full list locally.

## Fix

`drive-data-source.ts` enables mixed local reconciliation for folder listings. `graphql/items.ts` seeds and reconciles indexed members while preserving server-only email rows and the full server request.

## How it was found

_not recorded_

## Prevention

`queries/soup/graphql/items.test.ts` adds mixed folder cases, including hydrating a never-visited folder before the server response. `docs/AGENT_GUIDE/surfaces.md` records the expected behavior.

## Prior art

None found.
