---
pr: 2724
title: "fix[channels]: duplicate hover action menu"
date: 2026-04-21
area: "unknown"
crates: []
paths:
  - "js/app/packages/channel/Message/ActionMenu.tsx"
severity: user-facing
source: enriched
---

# fix[channels]: duplicate hover action menu

[#2724](https://github.com/macro-inc/macro/pull/2724), merged 2026-04-21.

## Symptom

A selected channel message could retain its action menu while another message's hover menu was open.

## Root cause

`ActionMenu` in `channel/Message/ActionMenu.tsx` treated selection as a reason to keep `HoverActions` visible.

## Fix

Remove the message-selection dependency from `ActionMenu`. Only an open emoji menu now requests persistent visibility.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
