---
pr: 8269
title: "fix(web): handle failures that voided promises dropped"
date: 2026-10-20
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/AiFilterInput.tsx"
  - "apps/web/src/features/block-call/component/use-call-again.ts"
  - "apps/web/src/features/block-channel/component/Compose.tsx"
  - "apps/web/src/features/block-fig/primitives/create-fig-editor.ts"
  - "apps/web/src/features/block-fig/views/fig-viewer.tsx"
  - "apps/web/src/features/block-md/component/MarkdownPopup.tsx"
  - "apps/web/src/features/block-pdf/component/PdfDocument.test.tsx"
  - "apps/web/src/features/block-pdf/component/PdfDocument.tsx"
  - "apps/web/src/features/block-pptx/components/effects-pane.tsx"
  - "apps/web/src/features/block-pptx/components/stage-context-menu.tsx"
  - "apps/web/src/features/block-pptx/primitives/create-slide-editor.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-psd/primitives/create-canvas-tools.ts"
  - "apps/web/src/features/block-psd/primitives/create-psd-commands.ts"
  - "apps/web/src/features/block-psd/views/layers-panel.tsx"
  - "apps/web/src/features/block-psd/views/psd-editor.tsx"
  - "apps/web/src/features/block-psd/views/text-editor.tsx"
  - "apps/web/src/features/block-write/primitives/create-docx-editor.ts"
  - "apps/web/src/features/channel/Call/CallStartedNotifier.tsx"
  - "apps/web/src/features/drive-view/views/PdfDetail.tsx"
  - "apps/web/src/lib/core/collab-surface/createCollabSurface.ts"
  - "apps/web/src/lib/core/component/Emoji/emojis.ts"
  - "apps/web/src/lib/core/fig-engine/client.ts"
severity: user-facing
source: backfilled
---

# fix(web): handle failures that voided promises dropped

[#8269](https://github.com/macro-inc/macro/pull/8269), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Reviewing every voided promise for #8265 and #8267 turned up user actions that could reject with no feedback, or that left the UI wrong. These fixes change user-visible behavior: new failure toasts, state resets, and one editor that now closes. So they're isolated here, and #8265 and #8267 can merge without them. Each area is its own commit, so one fix can be dropped without losing the rest.

Based on #8267. It can merge before or after the enforcement PR, which is also based on #8267. Before this PR, these files use the mechanical `fireAndForget` form, which reports but doesn't recover.

## Fix

- **pptx** (`c2a4310f2e`):
  - Review ▸ Spelling and F7 show "Spelling could not be checked." when the dictionary chunk fails to load. Before, nothing happened.
  - The effects slider resets its `running` flag in a `finally`. Before, one rejected apply froze the slider.
  - A failed layer render inside `startEditing` is reported, and editing continues on the base image. Before, every later `typeText` and `moveCaret` call rejected.
  - Copy link in the slide context menu shows "Could not copy link".
- **fig** (`74118dd726`):
  - Place image, pen finish, edit vector, paste, align and paste-to-replace read the engine before the edit queue. They now go through `runEdit`, which reports and shows `notifyError`.
  - A failed resize read shows one toast and stops the drag. Before, the drag got stuck.
  - `FigEngine.retain` releases its hold in `finally` and no longer re-raises every failed retained save.
- **psd** (`8d9c2ca616`):
  - The text editor closes when its layer read fails. Before, it stayed open but couldn't type, and Escape then **deleted the existing text layer**.
  - Paste (event and Edit ▸ Paste) shows "The image could not be pasted.".
  - Drop reports each unreadable file and still places the rest.
  - The effects toggle reads through the edit queue, so it applies after pending edits.
  - The move-tool pick falls back to the selection when the hit test fails.
- **pdf** (`0df4b0f904`):
  - Location calls report under `pdf-location`. This is the call where the "timed out" rejection escaped on main.
  - The leave-save always calls `event.retry(true)` and reports under `pdf-save`.
  - A drive-view PDF download failure shows "Unable to download file".
  - `PdfDocument.test.tsx` covers the location and leave-save paths.
- **channels** (`e0bde54f84`):
  - Call again and joining from an incoming-call notification show the existing "Failed to join call" toast.
  - Compose send shows "Failed to send message" for unexpected errors. It no longer reports validation errors that `handleSend` already shows.
- **docx** (`f68dc4a939`): undo and redo failures go to `options.onError`, which shows as the editor's toast.
- **markdown** (`d0e6b35bea`): a failed snippet-link copy shows "Could not copy link" and skips the copied check.
- **web** (`90e20ba2f3`):
  - A rejected AI filter shows "Couldn't apply that filter. Try again." and clears the spinner.
  - A failed collab-surface connect sets `connectionError` instead of loading forever.
  - The emoji catalog import starts once and reports a failure once.

Every new toast reuses a message the feature or app already shows elsewhere.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-pdf/component/PdfDocument.test.tsx`

## Prior art

_not recorded_
