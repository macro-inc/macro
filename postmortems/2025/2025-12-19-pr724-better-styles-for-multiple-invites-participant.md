---
pr: 724
title: "fix(channels): better styles for multiple invites - participant selector"
date: 2025-12-19
area: "channels"
crates: []
paths:
  - "js/app/packages/block-channel/component/ParticipantManager.tsx"
severity: user-facing
source: enriched
---

# fix(channels): better styles for multiple invites - participant selector

[#724](https://github.com/macro-inc/macro/pull/724), merged 2025-12-19.

## Symptom

The channel invite form used the singular Add Participant label with multiple selected invitees.

## Root cause

`ParticipantManager` used a fixed-height invite row and a hard-coded singular submit label.

## Fix

`ParticipantManager.tsx` gives the invite row a minimum height and padding on all sides so it can grow. The action label becomes plural when multiple invitees are selected.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
