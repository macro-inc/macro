---
pr: 5098
title: "fix(channel): display current team members when auto join is on"
date: 2026-07-22
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/CreateChannelModal.tsx"
severity: user-facing
source: enriched
---

# fix(channel): display current team members when auto join is on

[#5098](https://github.com/macro-inc/macro/pull/5098), merged 2026-07-22.

## Symptom

The create-channel dialog did not show which current team members would be included when auto-join was enabled.

## Root cause

`CreateChannelModal.tsx` did not load and render the current team's members for the auto-join state.

## Fix

The modal uses `useCurrentTeamQuery` and shows the members with names and user icons. The list makes the membership implied by auto-join visible before creation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5096](https://github.com/macro-inc/macro/pull/5096): adds the current team members on the backend for the corresponding channel creation setting.
