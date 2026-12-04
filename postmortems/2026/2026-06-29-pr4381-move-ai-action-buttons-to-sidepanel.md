---
pr: 4381
title: "fix(ui): move ai action buttons to sidepanel"
date: 2026-06-29
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/ChatWithAgentButton.tsx"
  - "js/app/packages/app/component/ResponsiveBlockToolbar.tsx"
  - "js/app/packages/app/component/side-panel/SidePanel.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitFileMenu.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingBody.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingSplitHeader.tsx"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/TopBar.tsx"
  - "js/app/packages/block-md/component/DispatchAgentMenu.tsx"
  - "js/app/packages/block-md/component/Notebook.tsx"
  - "js/app/packages/block-md/component/TopBar.tsx"
severity: user-facing
source: enriched
---

# fix(ui): move ai action buttons to sidepanel

[#4381](https://github.com/macro-inc/macro/pull/4381), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Move AI actions into side-panel sections, including in `CallRecordingBody.tsx` and `Email.tsx`. Give `ResponsiveBlockToolbar.tsx` a separate menu-tool list for the file menu.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
