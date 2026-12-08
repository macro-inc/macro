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
source: enriched
---

# fix(team-agents): show the default voice as chosen for an agent with none saved

[#10777](https://github.com/macro-inc/macro/pull/10777), merged 2026-11-14.

## Symptom

The agent Voice dialog showed Choose a voice even though the agent already used the starter default.

## Root cause

An absent saved voice became `null`, and the picker used that value directly.

## Fix

`settings/core/voices.ts` adds `currentVoice` to resolve the saved voice, default voice, or unresolved load state. `agent-voice-dialog.tsx` uses it so the default opens selected.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/core/voices.test.ts` covers saved, absent, and loading values.

## Prior art

None found.
