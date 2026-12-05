---
pr: 11628
title: "fix(agents): show an agent's live question as a card"
date: 2026-11-23
area: "agents"
crates:
  - "agent_inmem"
  - "web"
paths:
  - "apps/web/src/features/agent-activity/agent-typing.tsx"
  - "apps/web/src/features/agent-interactions/components/ElicitationCard.tsx"
  - "apps/web/src/features/agent-interactions/components/ElicitationForm.tsx"
  - "apps/web/src/features/agent-interactions/components/InteractionCard.test.tsx"
  - "apps/web/src/features/agent-interactions/components/InteractionCard.tsx"
  - "apps/web/src/features/agent-interactions/components/LiveElicitation.tsx"
  - "apps/web/src/features/agent-interactions/context/interaction.ts"
  - "apps/web/src/features/agent-interactions/primitives/create-interaction-controller.ts"
  - "apps/web/src/features/agent-interactions/state/elicitation-form.ts"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/component/parts/ElicitationPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/ElicitationPart.tsx"
  - "apps/web/src/features/block-agent/ui/ComposerNotice.tsx"
  - "apps/web/src/features/block-agent/ui/ToolCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/presentation.ts"
  - "crates/agent_inmem/src/domain/user_input.rs"
  - "crates/agent_inmem/src/inbound/ask_user.rs"
  - "crates/agent_inmem/src/inbound/ask_user/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/design/acp-elicitation.md"
severity: user-facing
source: enriched
---

# fix(agents): show an agent's live question as a card

[#11628](https://github.com/macro-inc/macro/pull/11628), merged 2026-11-23.

## Symptom

An agent question looked like an ordinary tool log row in the transcript. The corresponding channel preview used different framing.

## Root cause

The session and channel rendered the question with separate layouts rather than a shared interactive card.

## Fix

Add `ElicitationCard.tsx` with the requester, waiting status, question, form, and actions. Reuse it in the session transcript and channel interaction surface.

## How it was found

_not recorded_

## Prevention

`agent-interactions/components/InteractionCard.test.tsx` and `block-agent/component/parts/ElicitationPart.test.tsx` cover the rendered question surfaces.

## Prior art

None found.
