---
pr: 2211
title: "fix[email]: mobile rendering of images"
date: 2026-03-26
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/util/resolveEmailImages.ts"
severity: user-facing
source: enriched
---

# fix[email]: mobile rendering of images

[#2211](https://github.com/macro-inc/macro/pull/2211), merged 2026-03-26.

## Symptom

Proxied email images failed to render in the Tauri app.

## Root cause

`EmailMessageBody` assigned image sources directly, so the WebView fetched them without the authorization provided by `platformFetch`.

## Fix

`EmailMessageBody.tsx` resolves attachment content IDs first, then uses `fetchImagesViaPlatform` to fetch image blobs in Tauri. It revokes the object URLs on cleanup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
