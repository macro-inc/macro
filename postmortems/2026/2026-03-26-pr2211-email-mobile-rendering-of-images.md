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
source: backfilled
---

# fix[email]: mobile rendering of images

[#2211](https://github.com/macro-inc/macro/pull/2211), merged 2026-03-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Trying to get emails via `` tag `src` from the image proxy service was failing. The issue is that Tauri manages its own authorization and requires all networking to be done via `platformFetch`, while the image elements used native webkit networking. We add a step to the email image rendering where, if we are on tauri, we platformFetch all the image blobs.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
