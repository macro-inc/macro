---
pr: 13889
title: "fix(web): decide a teammate DM by one rule everywhere"
date: 2026-12-04
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-screen/dm-screen-button.tsx"
  - "apps/web/src/features/agents-view/views/agents-sidebar/teammate-agents-section.tsx"
  - "apps/web/src/features/channels-view/core/teammate-dms.test.ts"
  - "apps/web/src/features/channels-view/core/teammate-dms.ts"
  - "apps/web/src/features/settings/primitives/team-agent-status.ts"
  - "postmortems/2026/2026-12-04-pr13889-decide-a-teammate-dm-by-one-rule-everywhere.md"
severity: user-facing
source: written
---

# fix(web): decide a teammate DM by one rule everywhere

[#13889](https://github.com/macro-inc/macro/pull/13889), merged 2026-12-04.

## Symptom

A two-person private channel between a person and an agent teammate showed the teammate DM's banner, read-only composer (once the agent was removed) and teammate sidebar, as if it were the agent's DM. Chat's list and the Agents sidebar did not agree with that view on which conversations were teammate DMs.

## Root cause

Four places decided "the viewer's 1:1 DM with an agent teammate" by their own rules. `useDmAgentAccount` counted two participants but never checked the channel type; `listedInChat` checked the type but not the participant count; the Agents sidebar and the Screen button each counted participants their own way.

## Fix

`dmPartnerId` (a `direct_message` whose participants are exactly the viewer and one other) and `oneToOnePartnerId` in `channels-view/core/teammate-dms.ts` are the one rule; every view that asks the question calls it.

## How it was found

Code reading during a duplication audit of the agent teammate web code.

## Prevention

Unit tests for `dmPartnerId` cover a two-person non-DM channel, a three-person DM and a DM without the viewer. New views ask `dmPartnerId` instead of counting participants.

## Prior art

- [#13040](https://github.com/macro-inc/macro/pull/13040): the agent DM's Removed state comes from the account status; the shared rule keeps feeding it.
