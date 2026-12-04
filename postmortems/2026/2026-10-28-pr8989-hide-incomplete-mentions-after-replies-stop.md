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
source: backfilled
---

# fix(agents): hide incomplete mentions after replies stop

[#8989](https://github.com/macro-inc/macro/pull/8989), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Stopping an agent reply inside a Macro mention exposed the opening XML tag
and partial JSON in the settled transcript, including after reload.

MACRO-01a18099-52a0-7dfa-8289-39605459810c
MACRO-01a1793f-7e20-76ac-b064-cf77016cac6b

## Fix

- Keep the existing incomplete XML truncation enabled for agent-authored
  prose after streaming ends. Apply it independently of stop reason so an
  interrupted reply with no recorded cancellation also stays clean after
  reload. This deliberately covers all agent turn states; user prompts
  retain their original markup.
- Preserve completed chips, literal mention examples in Markdown code, and
  surrounding prose. Use the same behavior on
  desktop and mobile, without changing stored transcript content.
- Cover cancellation, interruption, remounting, chip preservation, and
  unchanged markdown rendering in unit tests. Add a browser fixture that
  exercises the real message and chip renderers through stop and reload.
- Update the web guidance and AI browser guide with the settled-reply rule.

Before and after in the real message-renderer fixture, restored as a cancelled
turn with a completed chip followed by an unfinished document mention:

| Before | After |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/browser-test/mentions.browser.e2e.ts`
- `apps/web/src/features/block-agent/browser-test/mentions.html`
- `apps/web/src/features/block-agent/browser-test/mentions.tsx`
- `apps/web/src/features/block-agent/browser-test/session.ts`
- `apps/web/src/features/block-agent/component/AgentMessage.test.tsx`
- `apps/web/src/features/block-agent/component/parts/TextPart.test.tsx`
- `apps/web/src/features/block-agent/component/parts/hideIncompleteMacroXml.test.ts`

## Prior art

_not recorded_
