---
pr: 3592
title: "fix(mentions): keep intra-channel mention navigation in place on mobile"
date: 2026-05-29
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/util/openInNewSplit.test.ts"
  - "js/app/packages/core/util/openInNewSplit.ts"
severity: user-facing
source: enriched
---

# fix(mentions): keep intra-channel mention navigation in place on mobile

[#3592](https://github.com/macro-inc/macro/pull/3592), merged 2026-05-29.

## Symptom

Tapping a mention of a message in the currently open channel on iOS sent the user to Soup and left the app stuck.

## Root cause

The mention helper used the presence of a mouse event to infer that split navigation was appropriate. WKWebView sends a mouse event for taps.

## Fix

Return false for mobile in `openInNewSplitForMention` in `js/app/packages/core/util/openInNewSplit.ts`. The already-open channel can then scroll to the message in place.

## How it was found

_not recorded_

## Prevention

Add a mobile case in `js/app/packages/core/util/openInNewSplit.test.ts`.

## Prior art

None found.
