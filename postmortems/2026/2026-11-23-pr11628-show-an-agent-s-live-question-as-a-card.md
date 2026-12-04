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
source: backfilled
---

# fix(agents): show an agent's live question as a card

[#11628](https://github.com/macro-inc/macro/pull/11628), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

A question an agent is waiting on was drawn as one more unframed tool row in the session transcript, so it read as part of the tool log, not as something asking for an answer. The same question in a channel reply's live tail used a hand-built bordered frame instead of the shared `Card`.

## Fix

- New presentational `ElicitationCard` (`agent-interactions/components/ElicitationCard.tsx`): a `Card` (`filled`, depth 3) region named "Agent question". The header holds an icon, "<agent> is asking", and the status ("Waiting for you" / "Waiting for an editor"). The body holds the question, a notice when the viewer can't answer, and the fields. The footer holds the decisions.
- `QuestionCard` composes it for form, URL and unsupported requests. `QuestionActions` gains a `card` layout that matches the approval card: Skip quiet on the left, Submit/Open `secondary` on the right, with no primary button inside a card. The unused `declineFirst` option is removed.
- **One refusal, labelled by its real effect.** Decline and Cancel are replaced by a single **Skip**. It sends `decline`, and the waiting note above the composer says so: "The agent is waiting for your answer above; Skip lets it continue without one." (Skip has no tooltip: at phone width no placement beside the button stays inside the card.) That is true for every agent today: Claude is told the user skipped, Codex gets empty answers, and Macro's own agents get the outcome as the tool result. Cancel is gone because no agent ends its turn for it. Claude aborts the tool call and carries on, and Codex can't tell it from a decline. Only the session's Stop ends the turn (the composer's Stop, or the typing row's Stop in a thread), so the card does not repeat it. A resolved decline reads **Skipped** (the chip says "Question skipped"). The email review's decline, which was labelled Cancel, is now **Skip** too.
- **The viewer's reason on the channel tail.** A channel member who can't edit the session saw "This agent is no longer available". They now see the session card's "Waiting for an editor" and "Only people who can edit this session can answer.", and nothing while access is still loading.
- **Submit waits for an answer.** It is disabled until every required field has one (it stays `secondary`: `.agents/rules/web/design-system.md` allows no primary button inside a card).
- **A skip reads as skipped to Macro's own agents.** The native AskUser tool result for a skip is now `{"action": "skipped"}` (`AskUserResponse::Skipped` in `crates/agent_inmem/src/inbound/ask_user.rs`), so the agent no longer says "you declined" under a record that says Skipped. Compatibility: `AskUserResponse` is only built and serialized in `agent_inmem`, and nothing deserializes it. It is the text the model reads, and the session log keeps it as the tool call's raw output. The fold reads raw output only for subagent results, and the web reads the fold's question outcome, not this JSON. Old rows that say `declined` stay readable as text, and deploy order does not matter.
- The agent guide (`docs/agent-guide/ai-chat.md`) describes the current card.
- The session (`ElicitationPart`) and the channel live tail (`InteractionCard`, now titled with the agent's name and its status) both render through the card, including the email/calend

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/11628)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-interactions/components/InteractionCard.test.tsx`
- `apps/web/src/features/block-agent/component/parts/ElicitationPart.test.tsx`

## Prior art

_not recorded_
