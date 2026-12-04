---
pr: 13211
title: "fix(agents): keep Send on screen beside a long model name"
date: 2026-12-03
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/browser-test/playwright.config.ts"
  - "apps/web/src/features/agents-view/browser-test/session-composer.browser.e2e.ts"
  - "apps/web/src/features/agents-view/browser-test/session-composer.html"
  - "apps/web/src/features/agents-view/browser-test/session-composer.tsx"
  - "apps/web/src/features/agents-view/views/shared/model-trigger-content.tsx"
  - "apps/web/src/features/block-agent/AGENTS.md"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): keep Send on screen beside a long model name

[#13211](https://github.com/macro-inc/macro/pull/13211), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

In a session block's composer, a long model name pushed Send (and Stop) out of
view. On phones that is every agent session not opened from the Agents list.
The bottom row's trailing group (model, dictation, Send/Stop) was
`flex shrink-0`, so it took the model trigger's whole name width: at
320–500px Send landed around x=690–726, and on desktop it sat past the
composer's right edge. A custom agent whose trigger also shows its model had a
second overflow: that model name could neither shrink nor truncate, so it
painted over the controls beside it.

## Fix

- `block-agent/ui/AgentInput.tsx`: the trailing group can shrink (`min-w-0`).
  Buttons never shrink, so only the model control gives up width and its name
  ends in an ellipsis; the trigger keeps its tooltip and card for the full name.
- `agents-view/views/shared/model-trigger-content.tsx`: a custom agent's model
  name takes only the width the agent's name leaves (`flex-1`, no basis) and
  truncates, so the agent's name stays readable.
- New backend-free browser regression
  (`agents-view/browser-test/session-composer.browser.e2e.ts`) mounting the
  Agents view's `ChatSessionInput` and a session block's `AgentInput`, plain and
  on a custom agent, with a very long model name plus effort and speed: Send
  and Stop stay inside the composer and viewport at 320/375/390/430px phone,
  500px and 768px tablet, and desktop, and the name ends in an ellipsis inside
  its trigger. The block cases fail before the fix on all three projects.
- `AGENTS.md` check entries for both features.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/browser-test/playwright.config.ts`
- `apps/web/src/features/agents-view/browser-test/session-composer.browser.e2e.ts`
- `apps/web/src/features/agents-view/browser-test/session-composer.html`
- `apps/web/src/features/agents-view/browser-test/session-composer.tsx`

## Prior art

_not recorded_
