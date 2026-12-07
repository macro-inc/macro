---
pr: 8938
title: "fix(desktop): load GIF search results in the desktop app"
date: 2026-10-27
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/index.tsx"
severity: user-facing
source: enriched
---

# fix(desktop): load GIF search results in the desktop app

[#8938](https://github.com/macro-inc/macro/pull/8938), merged 2026-10-27.

## Symptom

The native app GIF picker showed Couldn't load GIFs.

## Root cause

The global fetch wrapper sent GIF search through the native HTTP plugin, whose scope rejected the third-party host.

## Fix

`index.tsx` uses the webview's own fetch for the GIF API. The browser now makes the picker request directly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
