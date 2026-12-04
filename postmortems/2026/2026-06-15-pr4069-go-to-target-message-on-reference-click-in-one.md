---
pr: 4069
title: "fix(references): go to target message on reference click in one click"
date: 2026-06-15
area: "references"
crates: []
paths:
  - "js/app/packages/core/component/References.tsx"
severity: user-facing
source: enriched
---

# fix(references): go to target message on reference click in one click

[#4069](https://github.com/macro-inc/macro/pull/4069), merged 2026-06-15.

## Symptom

A channel-message reference in a document side panel took two clicks to reach the message. The first click opened the channel at the bottom.

## Root cause

`References.tsx` opened the split without message parameters and started a separate location call that could run before the channel was ready.

## Fix

`References` uses `navigateToChannelMessage` to pass the target with the split open and then wait for `goToLocationFromParams`. One click supplies the message to the opening split and the loaded channel.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3897](https://github.com/macro-inc/macro/pull/3897): Used the same channel target-navigation path for search-tool results.
- [#1034](https://github.com/macro-inc/macro/pull/1034): Corrected channel message parameters in the references panel.
