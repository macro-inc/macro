---
pr: 40
title: "fix[hotkeys]: add runWithInputFocused arg to relevant hotkeys"
date: 2025-11-10
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
severity: user-facing
source: enriched
---

# fix[hotkeys]: add runWithInputFocused arg to relevant hotkeys

[#40](https://github.com/macro-inc/macro/pull/40), merged 2025-11-10.

## Symptom

Shortcuts such as Change theme could disappear from the Command Menu.

## Root cause

`GlobalShortcuts` in `GlobalHotkeys.tsx` omitted `runWithInputFocused` on six registrations.

## Fix

Set `runWithInputFocused: true` on those registrations. They now remain eligible while an input has focus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
