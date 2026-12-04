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
source: backfilled
---

# fix(block-agent): let session errors expand to show the full message

[#7629](https://github.com/macro-inc/macro/pull/7629), merged 2026-10-06.

## Symptom

When an agent session turn fails, the error line in the transcript truncates with `…`. The runtime's error was only reachable through a hover `title` tooltip — slow, undiscoverable, and absent on touch. The error was also appended to an already-long label, so it was always the part cut off.

## Root cause

_not recorded_

## Fix

- `ActionLine`: with a `detail`, the label becomes a button with a caret; clicking unclamps the label and reveals the verbatim detail in a wrapping, selectable, scroll-capped block. Lines without detail render as before.
- `AgentMessage`: failed-turn label is just the instruction; the runtime message lives only in the expandable detail.
- Gallery example + tests updated; new `ActionLine.test.tsx`.

## How it was found

_not recorded_

## Prevention

- `bun run test` on ActionLine, AgentMessage, ControlPart tests: 40 passed
- `just check`: OK
- Not yet exercised in a browser.

## Prior art

_not recorded_
