---
pr: 4711
title: "fix(inbox): activate target message on channel notification click"
date: 2026-07-10
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/PreviewPanel.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/utils.ts"
severity: user-facing
source: backfilled
---

# fix(inbox): activate target message on channel notification click

[#4711](https://github.com/macro-inc/macro/pull/4711), merged 2026-07-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The new soup-view inbox opened the channel on a notification click but never highlighted the clicked message the way the old inbox did. This derives the target message from the driving notification (channel sends, replies, and mentions) and drives the channel block's target controller in both the preview and split paths, re-activating the target on every click.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
