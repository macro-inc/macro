---
pr: 13982
title: "fix(pptx): send typing and slider changes as they happen"
date: 2026-12-04
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/collaboration.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/components/format-pane.tsx"
  - "apps/web/src/features/block-pptx/components/notes-panel.tsx"
  - "apps/web/src/features/block-pptx/components/smartart/smartart-stage.tsx"
  - "apps/web/src/features/block-pptx/components/smartart/text-pane.tsx"
  - "apps/web/src/features/block-pptx/primitives/create-editor-commands.ts"
  - "apps/web/src/features/block-pptx/primitives/create-equation-editor.ts"
  - "apps/web/src/features/block-pptx/primitives/create-latest-sender.test.ts"
  - "apps/web/src/features/block-pptx/primitives/create-latest-sender.ts"
  - "apps/web/src/features/block-pptx/primitives/create-presentation-session.test.ts"
  - "apps/web/src/features/block-pptx/primitives/create-presentation-session.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/other-tabs.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/slide-master-tab.tsx"
  - "apps/web/src/features/block-pptx/primitives/create-smart-art.ts"
severity: user-facing
source: written
---

# fix(pptx): send typing and slider changes as they happen

[#13982](https://github.com/macro-inc/macro/pull/13982), merged 2026-12-04.

## Symptom

In the PowerPoint editor, speaker notes reached the slide and other people about 0.8 s after typing stopped, SmartArt and equation text lagged by 150 to 200 ms, and the Format pane's fill transparency only applied when the slider was released.

## Root cause

Quiet-period timers sat on the typing path (notes 800 ms, SmartArt 150 ms, equations 200 ms), added to limit engine work. The transparency slider applied on the range input's `change` event, which fires on release. Each edit also read the changed slides' outlines back from the worker before bumping their render versions, so a repaint waited for one extra worker round trip.

## Fix

A latest-wins sender replaces the timers: a change goes out at once, and changes made while it applies collapse into one more send. Notes typing is one undo group per burst, and undo and redo wait for any change still on its way so they never land ahead of it. Render versions move on the edit result, before the outline read. The slider applies on input, one undo group per drag. Notes key to engine went from p50 823 ms to 10 ms; Ctrl+B to repaint p95 from 90 ms to 48 ms.

## How it was found

A request to remove artificial delays from the editor; an inventory of every timer between a key and paint, then frame-timestamp measurements in the browser fixture.

## Prevention

Unit tests for the sender and for render versions moving before the outline read; a collaboration browser test where a peer must see notes while they are still being typed (keys 100 ms apart, never a pause).

## Prior art

- [#8509](https://github.com/macro-inc/macro/pull/8509): a slider committed every step and reconfigured a session; there the value was staged until close. Here the apply is cheap and coalesced, so live is right.
- [#3905](https://github.com/macro-inc/macro/pull/3905): a 2 s rename debounce was shortened to 400 ms; the same shape of bug, fixed here by removing the timer.
