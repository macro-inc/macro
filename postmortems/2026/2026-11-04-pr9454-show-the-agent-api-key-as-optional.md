---
pr: 9454
title: "fix(agents): show the agent API key as optional"
date: 2026-11-04
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(agents): show the agent API key as optional

[#9454](https://github.com/macro-inc/macro/pull/9454), merged 2026-11-04.

## Symptom

Selecting an Anthropic or OpenAI model in the agent editor made an optional API key look
required.

## Root cause

 `AgentEditorPage` rendered the input directly below the model picker without
identifying it as optional.

## Fix

`apps/web/src/features/settings/Agents.tsx` labels the API key optional and starts with
an Add key action. It explains the billing choice, handles cancellation, and keeps
saved-key and plan-gated states.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/Agents.test.tsx` checks that the form offers a key
without requiring one.

## Prior art

None found.
