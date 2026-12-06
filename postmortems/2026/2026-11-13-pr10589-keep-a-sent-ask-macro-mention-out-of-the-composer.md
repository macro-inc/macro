---
pr: 10589
title: "fix(agents): keep a sent Ask Macro mention out of the composer on Back"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentsView.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): keep a sent Ask Macro mention out of the composer on Back

[#10589](https://github.com/macro-inc/macro/pull/10589), merged 2026-11-13.

## Symptom

After sending an Ask Macro mention, revisiting the Agents view could put it back in the composer or overwrite a newer draft.

## Root cause

The route kept the original composer request in history, and the effect reseeded the draft when it encountered that request again.

## Fix

Store the request key in history entry state as soon as `AgentsView.tsx` seeds its draft. Skip reseeding the same request and ignore content updates that do not change its identity.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/agents-view/views/AgentsView.test.tsx` for history navigation and once-only seeding.

## Prior art

None found.
