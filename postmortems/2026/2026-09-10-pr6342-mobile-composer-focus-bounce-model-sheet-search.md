---
pr: 6342
title: "fix(agent): mobile composer focus bounce; model sheet search and Auto dedupe"
date: 2026-09-10
area: "agent"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/mobile/MobileSplitContainer.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.tsx"
  - "apps/web/src/features/block-agent/ui/model-groups.test.ts"
  - "apps/web/src/features/block-agent/ui/model-groups.ts"
severity: user-facing
source: enriched
---

# fix(agent): mobile composer focus bounce; model sheet search and Auto dedupe

[#6342](https://github.com/macro-inc/macro/pull/6342), merged 2026-09-10.

## Symptom

On mobile, tapping the agent composer could lose focus and dismiss the keyboard. Long model lists also lacked search in the sheet.

## Root cause

`MobileSplitContainer` keyed panels by content ID, which changes when a placeholder adopts its session ID. `AgentInput` also allowed default touch behavior on composer padding to override editor focus.

## Fix

Key mobile panels by split ID and prevent the default focus change on non-editor composer surfaces. Add search for long model catalogs in `AgentModelSelector.tsx` and suppress redundant group headings.

## How it was found

_not recorded_

## Prevention

`block-agent/ui/model-groups.test.ts` covers redundant and real model groups.

## Prior art

None found.
