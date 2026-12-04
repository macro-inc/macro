---
pr: 2510
title: "fix(upload): route videos to SFS when MIME type is missing"
date: 2026-04-10
area: "upload"
crates: []
paths:
  - "js/app/packages/core/util/upload.ts"
severity: user-facing
source: enriched
---

# fix(upload): route videos to SFS when MIME type is missing

[#2510](https://github.com/macro-inc/macro/pull/2510), merged 2026-04-10.

## Symptom

Dropping a MOV video into a channel input could send it to document storage instead of static file storage when the browser supplied an empty MIME type.

## Root cause

`chatRuleset` in `core/util/upload.ts` used the MIME-derived type to recognize media and did not fall back to the filename extension.

## Fix

`chatRuleset` extracts the filename extension and checks it against the supported image and video types. A matching extension sends the file to static storage even when the MIME check cannot classify it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
