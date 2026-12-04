---
pr: 2645
title: "fix(sidebar): styling for collapsed unread widget"
date: 2026-04-17
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): styling for collapsed unread widget

[#2645](https://github.com/macro-inc/macro/pull/2645), merged 2026-04-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Add `computeChannelLetters` and `ChannelLetterIcon` to `channels-unread-widget.tsx`. Use uppercase channel initials, with a second character for names sharing their first letter.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
