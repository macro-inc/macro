---
pr: 2417
title: "fix[lightbox]: exit with esc"
date: 2026-04-07
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/Lightbox.tsx"
severity: user-facing
source: enriched
---

# fix[lightbox]: exit with esc

[#2417](https://github.com/macro-inc/macro/pull/2417), merged 2026-04-07.

## Symptom

Escape did not reliably close the image lightbox.

## Root cause

`Lightbox.tsx` handled arrow keys only and registered the keyboard listener only when image navigation callbacks existed.

## Fix

`js/app/packages/core/component/Lightbox.tsx` registers the key handler for every open lightbox and closes through the dialog context on Escape. It removes the listener on cleanup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
