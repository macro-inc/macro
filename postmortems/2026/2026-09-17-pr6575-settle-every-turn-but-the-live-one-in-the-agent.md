---
pr: 6575
title: "fix(agents): settle every turn but the live one in the agent transcript"
date: 2026-09-17
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/component/Transcript.test.tsx"
  - "apps/web/src/features/block-agent/component/Transcript.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/state/live-turn.test.ts"
  - "apps/web/src/features/block-agent/state/live-turn.ts"
  - "apps/web/src/features/block-agent/ui/index.ts"
  - "apps/web/src/features/block-agent/ui/types.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): settle every turn but the live one in the agent transcript

[#6575](https://github.com/macro-inc/macro/pull/6575), merged 2026-09-17.

## Symptom

Talking to an agent session showed several shimmering **Thinking** rows, **Calling N tools** groups, shimmering tool titles, and working rows at the same time — one under each of several past turns.

Each `Message` decided it was in flight from its own `stop == null`. But the fold leaves a superseded turn's agent message at `stop: null` forever (`agent_fold`'s `begin_turn` closes it with no reason to stamp), and a runtime that dies mid-turn never stamps the tail. Real recordings in `crates/agent_fold` snapshots have several such agent messages per session. Read per message, every one of them looked live.

## Root cause

_not recorded_

## Fix

- New `state/live-turn.ts`: the live turn is decided **once**, from the block's single `working` truth — the newest non-control message, if it's the agent's and the session is working. Everything else has settled, whatever its `stop` says.
- `Message` now takes `inFlight` from the `Transcript` instead of deriving it; the tool-group "Calling" state and the working row are gated on it too.
- `ToolCallPart` settles calls the log left `pending`/`running` in a finished turn (`settledToolStatus`, as completed — not an invented failure), so tool cards, groups and nested subagent children stop shimmering with the turn.
- Gallery: new "AgentMessage (turn settles)" demo with a live/settled toggle.
- Agent guide updated: at most one shimmering row is ever expected.

## How it was found

_not recorded_

## Prevention

- `bunx vitest` for all 37 `block-agent` suites (286 tests), including new coverage in `live-turn.test.ts`, `AgentMessage.test.tsx`, `ToolCallPart.test.tsx`, `Transcript.test.tsx`.
- `just check` and `bun type-check` pass.
- Verified in the browser via the gallery demo:

[Live turn: Calling 2 tools / Thinking](https://cursor.com/agents/bc-1a286e5d-25f2-4024-94c0-47f154a27ee0/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fgallery_turn_in_flight_before.png)
[Settled turn: Called 2 tools / Thought, nested Bash card settled](https://cursor.com/agents/bc-1a286e5d-25f2-4024-94c0-47f154a27ee0/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fgallery_turn_settled_after.png)
[agent_turn_thinking_to_thought_toggle.mp4](https://cursor.com/agents/bc-1a286e5d-25f2-4024-94c0-47f154a27ee0/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fagent_turn_thinking_to_thought_toggle.mp4)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-1a286e5d-25f2-4024-94c0-47f154a27ee0?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-1a286e5d-25f2-4024-94c0-47f154a27ee0&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
