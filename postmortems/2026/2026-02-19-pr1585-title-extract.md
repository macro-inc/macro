---
pr: 1585
title: "fix: title extract"
date: 2026-02-19
area: "repo"
crates: []
paths:
  - "js/app/packages/entity/src/extractors/entity-title.tsx"
  - "js/app/packages/service-clients/service-storage/util/filename.ts"
severity: user-facing
source: enriched
---

# fix: title extract

[#1585](https://github.com/macro-inc/macro/pull/1585), merged 2026-02-19.

## Symptom

_not recorded_

## Root cause

`entity-title.tsx` routed document titles through separate task, Markdown, and generic branches, and `filename.ts` did not include images in its fully qualified block list.

## Fix

The title extractor uses one document branch and requests fully qualified block names while passing the file type through. `formatDocumentName` recognizes images as a block type that keeps the full name.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1519](https://github.com/macro-inc/macro/pull/1519): Earlier formatting fix in the entity title extractor.
