---
pr: 1862
title: "fix(fe-proxy): Remove spaces from url"
date: 2026-03-10
area: "fe-proxy"
crates: []
paths:
  - "js/app/packages/core/email/proxy-email-images.ts"
severity: user-facing
source: enriched
---

# fix(fe-proxy): Remove spaces from url

[#1862](https://github.com/macro-inc/macro/pull/1862), merged 2026-03-10.

## Symptom

_not recorded_

## Root cause

`proxyEmailImages` in `proxy-email-images.ts` used the raw image `src` attribute, including embedded whitespace.

## Fix

The helper strips whitespace from the image source as soon as it reads the attribute. The proxy therefore receives the normalized source.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
