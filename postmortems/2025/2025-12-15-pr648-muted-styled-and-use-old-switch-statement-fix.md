---
pr: 648
title: "fix(ShareButton): muted styled, and use old switch statement. fix(CommandConsole): remove fts switch."
date: 2025-12-15
area: "sharebutton"
crates: []
paths:
  - "js/app/packages/app/component/command/Konsole.tsx"
  - "js/app/packages/app/component/command/state.ts"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
severity: user-facing
source: enriched
---

# fix(ShareButton): muted styled, and use old switch statement. fix(CommandConsole): remove fts switch.

[#648](https://github.com/macro-inc/macro/pull/648), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The command menu in `js/app/packages/app/component/command/Konsole.tsx` drops its
full-text toggle and `state.ts` disables the full-text mode entry.
`js/app/packages/core/component/TopBar/ShareButton.tsx` renders the share action through
access-level branches inside a muted border.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#589](https://github.com/macro-inc/macro/pull/589): Also changes the share control's styling for contrast.
