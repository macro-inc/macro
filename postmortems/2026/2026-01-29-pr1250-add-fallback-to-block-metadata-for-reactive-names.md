---
pr: 1250
title: "fix(block-names): add fallback to block-metadata for reactive names"
date: 2026-01-29
area: "block-names"
crates: []
paths:
  - "js/app/packages/core/util/currentBlockDocumentName.ts"
severity: user-facing
source: enriched
---

# fix(block-names): add fallback to block-metadata for reactive names

[#1250](https://github.com/macro-inc/macro/pull/1250), merged 2026-01-29.

## Symptom

A block name could fail to reflect its document title when the primary name was unavailable.

## Root cause

`useBlockDocumentName` in `currentBlockDocumentName.ts` did not read `documentName` from `blockMetadataSignal` as a fallback.

## Fix

The hook now reads reactive block metadata before falling back to its default name. It returns the metadata title when available.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1201](https://github.com/macro-inc/macro/pull/1201): Changed reactivity in the same document name hooks.
