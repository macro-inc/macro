---
pr: 8669
title: "fix(home): make Home the active split when a row is clicked"
date: 2026-10-23
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeList.tsx"
severity: user-facing
source: backfilled
---

# fix(home): make Home the active split when a row is clicked

[#8669](https://github.com/macro-inc/macro/pull/8669), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Home rows act on press and cancel the mousedown, which keeps a shift-click from extending a text selection but also stops the browser from moving focus into Home. Split activation follows focus, so clicking a Home row while another split was active (for example right after dismissing a Calendar split's event details) left that split active, for every row type: the window title still named it, and arrow keys and Enter went to it. The row press now activates Home before the open, and on the inline path (a click without shift on desktop) Home's list takes focus after the open if Home is still the active split. An open that lands in another split (an item already open there, a calendar row that retargets an open Calendar split, a shift-click, or a tap on a phone) activates that split afterwards and keeps it, and never races a focus change in Home. Focusing Home's list on every press, as the first commit did, raced the split focus tracker's delayed check and left Home active after a calendar row retargeted the Calendar split.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
