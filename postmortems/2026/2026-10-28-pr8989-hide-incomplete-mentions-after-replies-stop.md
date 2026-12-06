---
pr: 8989
title: "fix(agents): hide incomplete mentions after replies stop"
date: 2026-10-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-agent/browser-test/mentions.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/mentions.html"
  - "apps/web/src/features/block-agent/browser-test/mentions.tsx"
  - "apps/web/src/features/block-agent/browser-test/session.ts"
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/component/parts/TextPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/TextPart.tsx"
  - "apps/web/src/features/block-agent/component/parts/hideIncompleteMacroXml.test.ts"
  - "apps/web/src/features/block-agent/component/parts/hideIncompleteMacroXml.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): hide incomplete mentions after replies stop

[#8989](https://github.com/macro-inc/macro/pull/8989), merged 2026-10-28.

## Symptom

Stopping an agent reply inside a mention could expose raw XML and partial JSON in the transcript, including after reload.

## Root cause

`TextPart` hid incomplete XML only while the response was streaming.

## Fix

`AgentMessage.tsx` enables incomplete-mention hiding for agent prose after streaming too. The helper preserves completed mentions and code examples without altering stored text.

## How it was found

_not recorded_

## Prevention

`AgentMessage.test.tsx`, `TextPart.test.tsx`, `hideIncompleteMacroXml.test.ts`, and `mentions.browser.e2e.ts` cover interrupted replies, remounting, and completed mentions.

## Prior art

None found.
