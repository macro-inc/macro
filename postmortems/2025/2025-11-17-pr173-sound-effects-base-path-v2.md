---
pr: 173
title: "Fix/sound effects base path v2"
date: 2025-11-17
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/util/sound.ts"
severity: user-facing
source: enriched
---

# Fix/sound effects base path v2

[#173](https://github.com/macro-inc/macro/pull/173), merged 2025-11-17.

## Symptom

Sound effects used invalid asset URLs when the app base path lacked a trailing slash.

## Root cause

The URL builders in `app/util/sound.ts` appended the sound path directly to `import.meta.env.BASE_URL`. A base of `/app` produced `/appsounds`.

## Fix

Add `getBasePath` to ensure the base ends in a slash. Use it in `_getSoundPath`, `playSound`, and `preloadSound` so the asset directory has the correct separator.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#170](https://github.com/macro-inc/macro/pull/170): Earlier fix for sound URLs in development touched the same URL builder.
