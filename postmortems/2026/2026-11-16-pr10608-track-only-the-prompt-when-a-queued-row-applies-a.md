---
pr: 10608
title: "fix(agents): track only the prompt when a queued row applies a snapshot"
date: 2026-11-16
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentComposer.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/context/create-queue-controller.ts"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.tsx"
  - "apps/web/src/features/changes/debug/Gallery.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): track only the prompt when a queued row applies a snapshot

[#10608](https://github.com/macro-inc/macro/pull/10608), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Follow-up to #10587. The queued-message row's server-snapshot effect read the editor's text, which subscribed the effect to the editor's own change signal. When a change was reported from inside a Lexical update listener, the effect re-ran there, where `setMarkdown` is deferred and the read back is stale, so the save baseline could hold the old text while the row stayed open. Reachable only when another user's edit arrives while the row is open and the user then empties the text and moves focus to the row's own Steer or remove control: retyping the old text was dropped, and a markup-only difference sent a spurious edit.

## Fix

- `QueuedPrompts.tsx`: the snapshot effect tracks only the prompt (`on(() => props.item.prompt, …)`), so reading the editor's text no longer subscribes it; the comments say why.
- `QueuedPrompts.tsx`: the row's item is rebuilt from every queue list change, so after a save the effect re-ran with the not-yet-echoed prompt and briefly put the old text back. It now skips only list snapshots still carrying the prompt from before the row's own save, until the server echoes the edit; everything else is re-checked on every rebuild, so a snapshot skipped over an open row is applied once the row is left.
- `create-queue-controller.ts`, `AgentComposer.tsx`: `edit` reports whether the server accepted the text. A refused save used to leave the row showing text the server never took, with no way to resend it; the row now shows the server's text again and the same text can be sent once more. The debug galleries' `onEdit` callbacks return nothing.
- `QueuedPrompts.test.tsx`: a snapshot on a closed, untouched row is applied and the next edit is sent; a list change with the pre-save prompt leaves a saved edit alone; a snapshot skipped over an open row is applied after Escape; a refused save shows the server text again and can be resent.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/AgentComposer.test.tsx`
- `apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx`

## Prior art

_not recorded_
