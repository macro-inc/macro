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
source: enriched
---

# fix(agents): keep Send on screen beside a long model name

[#13211](https://github.com/macro-inc/macro/pull/13211), merged 2026-12-03.

## Symptom

A long model name could push Send and Stop off a session composer, and a custom agent's model label could overlap nearby controls.

## Root cause

The trailing group in `AgentInput.tsx` refused to shrink. The custom model label also lacked a shrinkable width constraint.

## Fix

`AgentInput` lets the trailing group shrink while action buttons retain their size. `model-trigger-content.tsx` truncates the model name within the width left by the agent name.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/browser-test/session-composer.browser.e2e.ts` verifies Send and Stop remain visible in both composer hosts with a long model name.

## Prior art

None found.
