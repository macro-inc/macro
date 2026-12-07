---
pr: 5759
title: "Fix mobile layout for channel participants list scrolling"
date: 2026-08-19
area: "unknown"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Participants/ChannelParticipantsTab.tsx"
  - "apps/web/src/features/channel/Participants/ParticipantsList.tsx"
severity: user-facing
source: enriched
---

# Fix mobile layout for channel participants list scrolling

[#5759](https://github.com/macro-inc/macro/pull/5759), merged 2026-08-19.

## Symptom

The final rows in the mobile channel participant list could be obscured by the dock or lower accessory controls.

## Root cause

The virtual list used only safe-area padding while the mobile controls floated above the enclosing panel.

## Fix

Apply touch bottom padding based on `--mobile-content-inset-bottom` in `ChannelParticipantsTab.tsx`. Remove the virtual list's safe-area padding in `ParticipantsList.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
