---
pr: 640
title: "fix(agents): list chat agents that run on a machine in the desktop selector"
date: 2026-12-10
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/core/roster.ts"
  - "apps/web/src/features/agents-view/core/agent-kind.ts"
  - "apps/web/src/features/agents-view/core/recent-conversations.ts"
  - "apps/web/src/features/agents-view/views/AgentSessionListItem.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
severity: user-facing
source: written
---

# fix(agents): list chat agents that run on a machine in the desktop selector

[#640](https://github.com/macro-inc/macro-internal/pull/640).

## Symptom

A user's custom agent did not appear in the desktop app's model/agent
selector, while the mobile app listed it and could start it.

## Root cause

`persistedAgent` in `core/roster.ts` set an agent's kind from its harness
alone (`kindForHarness`), so every agent on a macrod runtime was a `coder`,
even one saved as a chat agent (`is_coding: false`). The desktop composer
(`NewChatPage`) lists only the agents of the current mode's kind, and Auto
reads as Chat, so such an agent was hidden unless the user switched to Code.
The phone list (`startableCustomAgents`) has no kind filter, so it showed.

## Fix

`kindForAgent` makes a macrod agent saved with `is_coding: false` (a
resident) kind `agent`; every other agent keeps its harness's kind, so a
Cursor agent stays a coder whatever was saved. A session's mode agrees with
the roster: `sessionKind` reads a macrod session whose bot the roster lists as
a chat agent as a chat, so its row opens and files under Chat. The Chat
composer sends no repository with a resident.

A saved Code default that pointed at a resident now reports the agent as
missing, since residents leave the Code list.

## How it was found

User report with screenshots; code reading compared how the phone list and the
desktop composer build their agent lists. The reported agent's saved row could
not be read from here, so the resident case is inferred from the symptom
(listed on phones, absent from the desktop Chat composer), which only a macrod
chat agent produces.

## Prevention

`roster.test.ts` asserts a macrod resident is kind `agent`, while a macrod
agent without the flag and a Cursor agent saved as chat stay `coder`;
`recent-conversations.test.ts` asserts a resident's session opens as a chat.

## Prior art

None found.
