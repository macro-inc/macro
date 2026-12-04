---
pr: 12424
title: "fix(desktop): open Drive filtered to documents on g then d"
date: 2026-11-29
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/go-to-documents.test.ts"
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/split-layout/tests/fixtures.ts"
  - "apps/web/src/features/drive-view/primitives/drive-search.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): open Drive filtered to documents on g then d

[#12424](https://github.com/macro-inc/macro/pull/12424), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-53: G then D (Go to Documents) opens unfiltered My Files instead of Drive filtered to documents

## Fix

The Documents link passed its type filter as one-shot split params, which Drive read before its split showed the new entry (it still held Home) and which a resumed Drive dropped, so Drive opened unfiltered. The link now names the filter in Drive's route search, as the Email links name their tab, so every open lands on `#/drive?s0.drive.type=doc-markdown`.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `log/fixes/df-53/evidence/after-run.out.json` (native Linux app, fresh profile): G then D from Home, from Mail (resumed Drive) and from Drive all land on `#/drive?s0.drive.type=doc-markdown` with the `1` badge on Filter files. Unit test: `log/fixes/df-53/evidence/after-unit.txt`.
- **Checks:** `just check`, apps/web type check, `bun run test src/components/app/app-sidebar src/components/app/split-layout src/features/drive-view` (339 tests, including the new `go-to-documents.test.ts`)

## Prior art

_not recorded_
