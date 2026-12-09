---
pr: 425
title: "fix(agent-cards): left-align agent result cards and name tasks by their subtype"
date: 2026-12-09
area: "agent-cards"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-cards/components/reference-card.tsx"
  - "apps/web/src/features/agent-cards/core/labels.test.ts"
  - "apps/web/src/features/agent-cards/core/labels.ts"
  - "apps/web/src/features/agent-cards/views/message-card.tsx"
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.tsx"
severity: user-facing
source: written
---

# fix(agent-cards): left-align agent result cards and name tasks by their subtype

[#425](https://github.com/macro-inc/macro-internal/pull/425).

## Symptom

In an agent session, an item card the agent showed (here a task) sat centered
in the transcript, away from the message text, and its subtitle said
"Document" although the item was a task.

## Root cause

`DisplayResultsToolCall` gave agent cards and cards groups `mx-auto`, so any
card narrower than the transcript centered. `itemKind` named a `document` by
its file type only; a task is an `md` document with a `task` subtype, so it
read "Document".

## Fix

The wrapper no longer centers; cards start at the message's left edge.
`itemKind` takes the loaded item's subtype (Task, Snippet, Skill) and channel
type (Direct message) before the file type, and the channel task card passes
`subType="task"` so it reads Task before the item loads.

## How it was found

User report with a screenshot; the cause was found by reading the code.

## Prevention

`core/labels.test.ts` covers the kind for each subtype, file type and item type.

## Prior art

- #12588 (`2026-12-01-pr12588-center-narrow-result-cards-in-agent-sessions.md`)
  added the centering this reverts; the wanted alignment is the message text's.
