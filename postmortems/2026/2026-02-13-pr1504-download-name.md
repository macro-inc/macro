---
pr: 1504
title: "fix: download name"
date: 2026-02-13
area: "repo"
crates: []
paths:
  - "js/app/packages/core/util/currentBlockDocumentName.ts"
  - "js/app/packages/service-clients/service-storage/util/filename.ts"
severity: user-facing
source: enriched
---

# fix: download name

[#1504](https://github.com/macro-inc/macro/pull/1504), merged 2026-02-13.

## Symptom

A downloaded document with an uppercase extension could receive a second extension.

## Root cause

The formatter in `js/app/packages/service-clients/service-storage/util/filename.ts` used a case-sensitive suffix check.

## Fix

Add the `caseInsensitiveSuffix` option to `formatDocumentName`. Enable it in `useBlockDocumentName` in `js/app/packages/core/util/currentBlockDocumentName.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#785](https://github.com/macro-inc/macro/pull/785): fixed the document download path for unknown and code blocks that uses the same filename helpers.
