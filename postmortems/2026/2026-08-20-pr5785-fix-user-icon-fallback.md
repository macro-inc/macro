---
pr: 5785
title: "fix(contact): fix user icon fallback"
date: 2026-08-20
area: "contact"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/UserTooltip.tsx"
severity: user-facing
source: enriched
---

# fix(contact): fix user icon fallback

[#5785](https://github.com/macro-inc/macro/pull/5785), merged 2026-08-20.

## Symptom

The contact tooltip could show a blank avatar-sized space while its content loaded.

## Root cause

`UserTooltip.tsx` gave the avatar Suspense boundary an empty height-eight div as fallback.

## Fix

The boundary uses `null` while suspended. It no longer renders the empty placeholder box.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
