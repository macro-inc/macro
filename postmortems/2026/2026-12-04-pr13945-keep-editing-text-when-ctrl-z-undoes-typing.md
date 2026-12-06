---
pr: 13945
title: "fix(pptx): keep editing text when Ctrl+Z undoes typing"
date: 2026-12-04
area: "pptx"
crates:
  - "crates/pptx_engine"
  - "apps/web"
paths:
  - "crates/pptx_engine/src/edit.rs"
  - "crates/pptx_engine/src/edit/test.rs"
  - "crates/pptx_engine/src/wasm.rs"
  - "apps/web/src/lib/core/pptx-engine/protocol.ts"
  - "apps/web/src/lib/core/pptx-engine/pptx.worker.ts"
  - "apps/web/src/lib/core/pptx-engine/wasm-module.ts"
  - "apps/web/src/features/block-pptx/context/pptx-editor-context.tsx"
  - "apps/web/src/features/block-pptx/queries/presentation-engine.ts"
  - "apps/web/src/features/block-pptx/primitives/create-presentation-session.ts"
  - "apps/web/src/features/block-pptx/primitives/create-slide-editor.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-pptx/browser-test/fixture.tsx"
  - "apps/web/src/features/block-pptx/browser-test/pptx-text-undo.browser.e2e.ts"
severity: user-facing
source: written
---

## Symptom

Ctrl+Z while typing in a slide text box left text editing and selected the
box instead of undoing only the typing.

## Root cause

The editor view's `undo` and `redo` always stopped editing before undoing,
and nothing recorded whether a step was a text edit of the box being edited.

## Fix

Undo steps carry ids (engine and Loro meta); the slide editor notes the text
steps it makes with the selection around them, and undoes or redoes such a
step in place, restoring the selection. Other steps end editing as before.
Undo and redo are queued so quick repeats see each other's result.

## How it was found

Reported while typing in a slide title; the view's `undo` showed the
unconditional `stopEditing()`.

## Prevention

`pptx-text-undo.browser.e2e.ts` runs each case against the local and the
collaborative engine; the engine test pins step ids across the stacks.

## Prior art

#7448 (DOCX): undo ran against unflushed typing; the fix flushed it and
restored the caret. Same lesson: undo must act on the live editing state,
not tear it down.
