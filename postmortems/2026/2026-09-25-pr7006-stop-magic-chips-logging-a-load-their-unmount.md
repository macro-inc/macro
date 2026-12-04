---
pr: 7006
title: "fix(web): stop magic chips logging a load their unmount abandoned"
date: 2026-09-25
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/create-magic-chip-model.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/create-magic-chip-model.ts"
severity: user-facing
source: backfilled
---

# fix(web): stop magic chips logging a load their unmount abandoned

[#7006](https://github.com/macro-inc/macro/pull/7006), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Channels with many agent announcements flood the console with `[magic-chip] session log could not be folded`.

The channel list is virtualized, so scrolling mounts and unmounts chips. A chip that unmounts mid-load releases the shared `AgentSession`; when it was the last holder, the in-flight work rejects:

- during the fetch, `fetchAndFold` throws `AgentSessionReleased`, the type that exists precisely so a mid-fetch unmount isn't reported as a fault
- after the load, `closeSession` has dropped the fold machine, so `snapshot()` → `readSession` rejects

The chip's catch logged both. It now ignores rejections once its own cleanup has run; failures while mounted still log.

Not in scope: each remount still refetches the whole log, since the session closes at zero references.

Test: `create-magic-chip-model.test.ts` gains a case that rejects one unmounted and one mounted chip's load; it fails without the guard.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/create-magic-chip-model.test.ts`

## Prior art

_not recorded_
