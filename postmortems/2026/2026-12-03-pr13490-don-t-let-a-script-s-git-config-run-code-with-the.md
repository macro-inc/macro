---
pr: 13490
title: "fix(teammate): don't let a script's .git config run code with the agent's credentials"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/agent-teammates.md"
  - "nix/macro-box/AGENTS.md"
  - "nix/macro-box/files/start-agent"
  - "nix/macro-box/files/test-start-agent.sh"
  - "packages/teammate/AGENTS.md"
  - "packages/teammate/behavior/capabilities/calls/brain.ts"
  - "packages/teammate/behavior/capabilities/calls/context/voice.ts"
  - "packages/teammate/behavior/capabilities/calls/test/brain.test.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/context.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/live.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/repository.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/sandbox.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/trust.test.ts"
  - "packages/teammate/behavior/context/index.ts"
  - "packages/teammate/behavior/context/startup.ts"
  - "packages/teammate/behavior/context/test/startup.test.ts"
  - "packages/teammate/commands.ts"
severity: user-facing
source: enriched
---

# fix(teammate): don't let a script's .git config run code with the agent's credentials

[#13490](https://github.com/macro-inc/macro/pull/13490), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The credentialed agent Git process trusted repository configuration and hooks stored in a checkout writable by sandboxed scripts.

## Fix

`agentGit` constrains configuration and helper execution for the agent's Git calls. The launcher rebuilds trusted checkout configuration at startup, and the sandbox makes the Git configuration and hooks read-only.

## How it was found

A teammate investigation identified the trust-boundary issue.

## Prevention

`packages/teammate/behavior/capabilities/heartbeat/test/trust.test.ts` and `nix/macro-box/files/test-start-agent.sh` cover trusted Git behavior and launcher setup.

## Prior art

- [#13461](https://github.com/macro-inc/macro/pull/13461): added agent-mediated Git pushes for scripts.
