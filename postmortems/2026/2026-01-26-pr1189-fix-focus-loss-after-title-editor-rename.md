---
pr: 1189
title: "fix(md): fix focus loss after title editor rename"
date: 2026-01-26
area: "md"
crates: []
paths:
  - "js/app/packages/core/util/currentBlockDocumentName.ts"
severity: user-facing
source: enriched
---

# fix(md): fix focus loss after title editor rename

[#1189](https://github.com/macro-inc/macro/pull/1189), merged 2026-01-26.

## Symptom

The Markdown title editor lost focus after a rename.

## Root cause

In `core/util/currentBlockDocumentName.ts`, the block memo read reactive metadata before creating an updated-name lookup, allowing the lookup to be recreated when the metadata changed.

## Fix

Create the `useUpdatedDssItemName` lookup once per `useBlockDocumentName` call using `useBlockId`. Read that result inside the returned name accessor.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
