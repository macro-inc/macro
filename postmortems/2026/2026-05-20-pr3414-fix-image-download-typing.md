---
pr: 3414
title: "fix(downloads): fix image download typing"
date: 2026-05-20
area: "downloads"
crates: []
paths:
  - "js/app/packages/core/util/imageActions.ts"
severity: user-facing
source: enriched
---

# fix(downloads): fix image download typing

[#3414](https://github.com/macro-inc/macro/pull/3414), merged 2026-05-20.

## Symptom

Downloading a non-PNG chat image gave the file a PNG extension.

## Root cause

The image download utility used a fixed filename extension regardless of the response blob's media type.

## Fix

`imageActions.ts` maps the blob's MIME type to an extension and uses it in the download filename.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
