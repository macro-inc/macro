---
pr: 12193
title: "fix(starter-agent): honor the name chosen in an invite"
date: 2026-11-25
area: "starter-agent"
crates:
  - "starter-agent"
paths:
  - "docs/agent-guide/settings.md"
  - "docs/design/agent-teammates.md"
  - "packages/starter-agent/AGENT.md"
  - "packages/starter-agent/AGENTS.md"
  - "packages/starter-agent/README.md"
  - "packages/starter-agent/behavior/capabilities/identity/prompt.ts"
  - "packages/starter-agent/behavior/capabilities/identity/test/identity.test.ts"
  - "packages/starter-agent/behavior/events/handlers/identity.ts"
severity: user-facing
source: enriched
---

# fix(starter-agent): honor the name chosen in an invite

[#12193](https://github.com/macro-inc/macro/pull/12193), merged 2026-11-25.

## Symptom

An agent invited with a chosen name could still ask its owner what to call it on its first wake.

## Root cause

The wake prompt treated missing identity memory as proof that there was no name, ignoring the name stored by the invite.

## Fix

The starter agent's identity behavior uses the configured name when there is no saved identity. It keeps existing identity memory authoritative and asks for a name only when no usable name is available.

## How it was found

_not recorded_

## Prevention

`packages/starter-agent/behavior/capabilities/identity/test/identity.test.ts` covers configured and saved identity.

## Prior art

- [#11198](https://github.com/macro-inc/macro/pull/11198): Earlier name-aware prompt adapted by this change.
