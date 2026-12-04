---
pr: 7188
title: "fix(calls): wait for each device permission before the next"
date: 2026-09-29
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/meetings/primitives/meeting-media.test.ts"
  - "apps/web/src/features/meetings/primitives/meeting-media.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(calls): wait for each device permission before the next

[#7188](https://github.com/macro-inc/macro/pull/7188), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Call setup asked for the camera and microphone in one `getUserMedia` call. The browser then queued both permission prompts instead of waiting for the first one to finish.

Setup now requests the microphone, waits until that prompt settles, and only then requests the camera. Turning a device on while the other prompt is still open does not start a second capture. A denied microphone still continues to the camera request, and leaving setup still drops a late permission result.

## How it was found

_not recorded_

## Prevention

- [x] `bunx vitest run src/features/meetings/primitives/meeting-media.test.ts` (12 passed)
- [x] Biome, oxlint, and ast-grep on the changed TypeScript files
- [ ] Confirm in a browser that the microphone prompt appears alone, and the camera prompt appears only after that one is answered



<div><a href="https://cursor.com/agents/bc-c8289570-1882-4507-a449-d64fc4f61b4a?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-c8289570-1882-4507-a449-d64fc4f61b4a&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
