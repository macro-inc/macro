---
pr: 833
title: "fix(agents): list every custom agent in the desktop selector, whatever the mode"
date: 2026-12-10
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/agents-view/core/agent-kind.ts"
severity: user-facing
source: written
---

# fix(agents): list every custom agent in the desktop selector, whatever the mode

[#833](https://github.com/macro-inc/macro-internal/pull/833).

## Symptom

Custom agents were still missing from the desktop app's model/agent selector
after #640, while the phone app listed them.

## Root cause

The desktop composer (`NewChatPage`) handed the selector only the agents of
the current mode's kind (`options()`), and Auto reads as Chat. A custom agent
on a machine or on Cursor is a coding agent unless it was saved as a chat
agent, so in Auto or Chat it was not in the selector at all; it only showed
after switching to Code. #640 fixed the narrower case of a machine agent saved
as a chat agent, by changing its kind, and left the filter in place, so every
coding custom agent stayed hidden. The phone list has no kind filter.

## Fix

The selector lists every agent the roster has, in every mode. Picking one of
the other kind switches the composer to that agent's mode, as an `@` mention
already does; Auto keeps a chat agent and switches to Code for a coding one
(`composerModeForAgent`).

## How it was found

Code reading: compared what the desktop selector is given with the phone
list, after the earlier fix's postmortem showed it only changed agent kinds.
The reported agent's saved row could not be read from here.

## Prevention

`agent-kind.test.ts` covers the mode a pick switches to.

## Prior art

- [#640](https://github.com/macro-inc/macro-internal/pull/640)
  (`2026-12-10-pr640-list-chat-agents-that-run-on-a-machine-in-the-desktop-selector.md`):
  fixed the symptom for machine chat agents only by changing their kind;
  lesson: fix the filter that hides agents, not each agent's classification.
