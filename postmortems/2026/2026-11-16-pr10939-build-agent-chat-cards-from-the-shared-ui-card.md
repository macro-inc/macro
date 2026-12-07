---
pr: 10939
title: "fix(agent-cards): build agent chat cards from the shared ui Card"
date: 2026-11-16
area: "agent-cards"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/src/features/agent-cards/components/agenda.tsx"
  - "apps/web/src/features/agent-cards/components/collection.tsx"
  - "apps/web/src/features/agent-cards/components/event-card.tsx"
  - "apps/web/src/features/agent-cards/components/kit/card.tsx"
  - "apps/web/src/features/agent-cards/components/kit/parts.tsx"
  - "apps/web/src/features/agent-cards/components/reference-card.tsx"
  - "apps/web/src/features/agent-cards/components/routine-card.tsx"
  - "apps/web/src/features/agent-cards/components/tags-card.tsx"
  - "apps/web/src/features/agent-cards/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/FailureNoticeCard.tsx"
  - "apps/web/src/features/block-agent/ui/ToolApprovalCard.tsx"
severity: user-facing
source: enriched
---

# fix(agent-cards): build agent chat cards from the shared ui Card

[#10939](https://github.com/macro-inc/macro/pull/10939), merged 2026-11-16.

## Symptom

Agent chat's tool, approval, and failure cards looked inconsistent with other cards in light and dark themes.

## Root cause

The agent-card kit built its own panel borders, tiles, pills, and controls.

## Fix

`agent-cards/components/kit/card.tsx` composes the shared UI `Card`, and `kit/parts.tsx` uses shared item and metadata primitives. Agent cards, approvals, and failure notices adopt the shared treatment.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
