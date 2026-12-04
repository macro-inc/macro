---
pr: 2641
title: "fix[mobile]: don't focus new splitcontainers on mobile"
date: 2026-04-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitContainer.tsx"
  - "js/app/packages/channel/Input/ChannelInput.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: don't focus new splitcontainers on mobile

[#2641](https://github.com/macro-inc/macro/pull/2641), merged 2026-04-16.

## Symptom

New splits and channel inputs could take focus on mobile.

## Root cause

`SplitContainer` ran its focus path on mobile, and an explicit channel `autofocus` prop
could override the mobile default.

## Fix

`js/app/packages/app/component/split-layout/components/SplitContainer.tsx` skips the
focus path on mobile. `js/app/packages/channel/Input/ChannelInput.tsx` also gates
autofocus on a non-mobile device.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
