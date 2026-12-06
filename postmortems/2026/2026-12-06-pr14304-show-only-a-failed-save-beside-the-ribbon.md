---
pr: 14304
title: "fix(pptx): show only a failed save beside the ribbon, not Saved"
date: 2026-12-06
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/pptx-chart-data.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/browser-test/pptx-editor.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/browser-test/pptx-font-picker.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "docs/agent-guide/documents.md"
  - "postmortems/2026/2026-12-06-pr14304-show-only-a-failed-save-beside-the-ribbon.md"
severity: user-facing
source: written
---

# fix(pptx): show only a failed save beside the ribbon, not Saved

[#14304](https://github.com/macro-inc/macro/pull/14304).

## Symptom

The desktop presentation editor kept a routine Saved / Unsaved changes / Saving… status beside Print after it was asked to be removed.

## Root cause

When the phone layout moved its save state to an error-only button, the desktop ribbon's end slot kept rendering the routine status from the shared `saveLabel`.

## Fix

The desktop end slot renders `pptx-save-state` only when a save fails, as a red Save failed button that retries, matching the phone header. Cmd/Ctrl+S still saves.

## How it was found

A visual sweep checking the requested removal.

## Prevention

The editor's browser tests assert no save status appears while editing and saving, and that a refused save still shows Save failed.

## Prior art

The phone header (`views/mobile/editor-layout.tsx`) already shows only a failed save; the desktop now follows it.
