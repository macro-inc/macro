---
pr: 10777
title: "fix(team-agents): show the default voice as chosen for an agent with none saved"
date: 2026-11-14
area: "team-agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/components/agent-voice-dialog.tsx"
  - "apps/web/src/features/settings/core/voices.test.ts"
  - "apps/web/src/features/settings/core/voices.ts"
severity: user-facing
source: backfilled
---

# fix(team-agents): show the default voice as chosen for an agent with none saved

[#10777](https://github.com/macro-inc/macro/pull/10777), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

An agent teammate with no saved voice speaks with the starter agent's default (Aura-2 Thalia). The agent's voice request returns 404 in that case, which the client turns into `null`. The Members → Voice dialog then showed a blank "Choose a voice" picker instead of the voice the agent actually uses.

## Fix

- `core/voices.ts`: `defaultAgentVoice` (`aura-2-thalia-en`, the starter agent's `defaultVoice`) and `currentVoice(saved)`. `currentVoice` returns the saved voice, the default when none is saved, and nothing while the voice is still loading.
- `agent-voice-dialog.tsx` uses `currentVoice` for the agent's current voice, so the default opens selected, and picking it again doesn't count as a change.
- Unit tests for all three cases.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/core/voices.test.ts`

## Prior art

_not recorded_
