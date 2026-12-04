---
pr: 2327
title: "fix(email): remove draft saving spinner from compose"
date: 2026-04-01
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
  - "js/app/packages/block-email/component/compose/ComposeContext.ts"
  - "js/app/packages/block-email/component/compose/ComposeToolbar.tsx"
severity: user-facing
source: backfilled
---

# fix(email): remove draft saving spinner from compose

[#2327](https://github.com/macro-inc/macro/pull/2327), merged 2026-04-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Removes the spinning icon that appears while a draft is being saved in both `Compose.tsx` (new email) and `BaseInput.tsx` (thread reply)
- The trash/delete draft icon now stays visible whenever a draft exists, instead of being swapped with a spinner during save
- Cleans up unused `isDraftSaving`/`laggedIsDraftSaving` state and `stickyGate` imports

## How it was found

_not recorded_

## Prevention

- [ ] Open a new email compose, type content, verify trash icon appears after draft saves and stays visible during subsequent saves
- [ ] Open a thread reply, type content, verify trash icon appears after draft saves and stays visible during subsequent saves
- [ ] Verify no spinner appears while draft is saving in either compose location
- [ ] Verify send button spinner still works when sending

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
