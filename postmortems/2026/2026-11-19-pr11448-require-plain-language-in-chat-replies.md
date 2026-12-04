---
pr: 11448
title: "fix(starter-agent): require plain language in chat replies"
date: 2026-11-19
area: "starter-agent"
crates:
  - "starter-agent"
paths:
  - "packages/starter-agent/AGENT.md"
  - "packages/starter-agent/AGENTS.md"
  - "packages/starter-agent/behavior/capabilities/chat/DESIGN.md"
  - "packages/starter-agent/behavior/capabilities/chat/context.ts"
  - "packages/starter-agent/behavior/capabilities/chat/outgoing.ts"
  - "packages/starter-agent/behavior/capabilities/chat/prompt.ts"
  - "packages/starter-agent/behavior/capabilities/chat/test/outgoing.test.ts"
  - "packages/starter-agent/behavior/index.ts"
severity: user-facing
source: enriched
---

# fix(starter-agent): require plain language in chat replies

[#11448](https://github.com/macro-inc/macro/pull/11448), merged 2026-11-19.

## Symptom

Starter agent replies could expose SDK names and internal execution details.

## Root cause

The chat guidance did not consistently require plain descriptions, and the shared outgoing chat path had no advisory check for internal wording.

## Fix

The starter agent charter and chat prompt require plain descriptions, including for failures. The shared chat capability logs fixed categories for suspected internal wording without altering delivery.

## How it was found

_not recorded_

## Prevention

`packages/starter-agent/behavior/capabilities/chat/test/outgoing.test.ts` covers the advisory and delivery behavior.

## Prior art

None found.
