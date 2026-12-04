---
pr: 7629
title: "fix(block-agent): let session errors expand to show the full message"
date: 2026-10-06
area: "block-agent"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/ActionLine.test.tsx"
  - "apps/web/src/features/block-agent/ui/ActionLine.tsx"
severity: user-facing
source: enriched
---

# fix(block-agent): let session errors expand to show the full message

[#7629](https://github.com/macro-inc/macro/pull/7629), merged 2026-10-06.

## Symptom

An agent turn failure showed a truncated transcript line, and touch users could not see the full hover tooltip.

## Root cause

`AgentMessage` appended the runtime error to a long label, while `ActionLine` exposed full details only through a hover title.

## Fix

`ActionLine.tsx` renders a disclosure button when detail is available and expands to wrapping, selectable text. `AgentMessage.tsx` uses a short instruction as the failed-turn label.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-agent/ui/ActionLine.test.tsx` exercises expanding details, and `component/AgentMessage.test.tsx` updates the failed-turn expectations.

## Prior art

None found.
