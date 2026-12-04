---
pr: 6147
title: "fix(ios): text selection menu focus bug"
date: 2026-09-02
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/component/TouchSelectionToolbar.tsx"
severity: user-facing
source: enriched
---

# fix(ios): text selection menu focus bug

[#6147](https://github.com/macro-inc/macro/pull/6147), merged 2026-09-02.

## Symptom

Tapping the Markdown text selection toolbar on an iPhone could move focus out of the editor.

## Root cause

WKWebView on physical devices could still synthesize `mousedown` after canceled `pointerdown`. Its default action moved focus to a focusable ancestor.

## Fix

In `TouchSelectionToolbar.tsx`, prevent the default mouse-down action at the toolbar level. Remove the individual pointer-down handlers made redundant by the shared handler.

## How it was found

The behavior was documented on physical iPhones and did not reproduce in the iOS Simulator.

## Prevention

Document the physical-device focus invariant in `apps/web/AGENTS.md`.

## Prior art

None found.
