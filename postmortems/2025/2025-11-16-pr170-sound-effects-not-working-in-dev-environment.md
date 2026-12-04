---
pr: 170
title: "Fix sound effects not working in dev environment"
date: 2025-11-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/util/sound.ts"
severity: user-facing
source: enriched
---

# Fix sound effects not working in dev environment

[#170](https://github.com/macro-inc/macro/pull/170), merged 2025-11-16.

## Symptom

Sound effects failed to play in the dev environment where the app was served under `/app`.

## Root cause

`js/app/packages/app/util/sound.ts` built root-relative `/sounds/` URLs, ignoring the Vite base path.

## Fix

Use `import.meta.env.BASE_URL` in `_getSoundPath`, `playSound`, and `preloadSound`. Both WAV and fallback MP3 requests now resolve under the configured base.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
