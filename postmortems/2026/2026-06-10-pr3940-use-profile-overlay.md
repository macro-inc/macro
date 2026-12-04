---
pr: 3940
title: "fix(call): use profile overlay"
date: 2026-06-10
area: "call"
crates: []
paths:
  - "js/app/packages/channel/Call/CallOverlay.tsx"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix(call): use profile overlay

[#3940](https://github.com/macro-inc/macro/pull/3940), merged 2026-06-10.

## Symptom

Remote call tiles without video used initials even when the participant had a profile picture.

## Root cause

`ParticipantTile` in `CallOverlay.tsx` rendered its own initials fallback and did not use the profile avatar component.

## Fix

`CallOverlay.tsx` shares `ParticipantAvatar` between local and remote tiles. The remote tile looks up the profile picture and keeps an initials fallback where a picture is unavailable.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
