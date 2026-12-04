---
pr: 4845
title: "fix: 1p trigger on channel name"
date: 2026-07-14
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/CreateChannelModal.tsx"
severity: user-facing
source: enriched
---

# fix: 1p trigger on channel name

[#4845](https://github.com/macro-inc/macro/pull/4845), merged 2026-07-14.

## Symptom

A password manager could activate on the new-channel name field.

## Root cause

The name input in `channel/CreateChannelModal.tsx` had no autocomplete or password-manager suppression attributes.

## Fix

The field adds `autocomplete="off"` and `data-1p-ignore`. Those attributes identify it as a field to skip.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
