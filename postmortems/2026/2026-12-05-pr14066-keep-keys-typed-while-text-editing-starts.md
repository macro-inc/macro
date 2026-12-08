---
pr: 14066
title: "fix(pptx): keep keys typed while text editing starts"
date: 2026-12-05
area: "pptx"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-pptx/primitives/create-slide-editor.ts"
  - "apps/web/src/features/block-pptx/primitives/create-editor-commands.ts"
  - "apps/web/src/features/block-pptx/primitives/create-spell-check.ts"
  - "apps/web/src/features/block-pptx/browser-test/pptx-early-keys.browser.e2e.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: written
---

## Symptom

Keys pressed right after starting to edit text were lost or misapplied:
End ignored after a double-click, typing replaced the whole text, Tab in a
table cell moved to the speaker notes, characters typed into a new text box
vanished. Spelling underlines stayed at old word positions after edits.

## Root cause

Starting an edit waits for the worker's text layout, and the hidden text
input took the keyboard only after that. Keys in between went to the
slide's shape-selected handlers, and text commands issued early did not wait
for each other. The underline list kept geometry from the last check.

## Fix

The input takes the keyboard as soon as an edit starts or is about to
(`expectEditing`), text commands run in turn (`inTurn`) once editing has
started, and underlines show only while their body's text matches what was
checked.

## How it was found

A UI sweep of the editor typing at full speed after each way of starting an
edit; reproduced by pressing End and typing with no wait after a
double-click.

## Prevention

`pptx-early-keys.browser.e2e.ts` presses keys with no wait after each way of
starting an edit, including Tab, Escape and Ctrl+Z, and checks an underline
never stays where its word was.

## Prior art

#13588: focus must be on the live input before the first key. #13918 in this
stack buffers presses during a box's first layout load, scoped to that load.
