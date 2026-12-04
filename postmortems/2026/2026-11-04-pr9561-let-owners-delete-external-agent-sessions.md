---
pr: 9561
title: "fix(agents): let owners delete external agent sessions"
date: 2026-11-04
area: "agents"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/src/outbound/routing.rs"
  - "crates/agent_harness/src/outbound/routing/test.rs"
severity: user-facing
source: backfilled
---

# fix(agents): let owners delete external agent sessions

[#9561](https://github.com/macro-inc/macro/pull/9561), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Deleting a session served by an external (macrod) agent failed with "container unavailable". Container teardown refused the external kind, so the delete stopped before removing the session row, and the session could not be deleted.

## Fix

- `routing.rs`: teardown is a no-op for external sessions, because their operator hosts the runtime and no provider holds anything to release. Every other provider operation still refuses them.
- `routing/test.rs`: adds a routing test for this behavior.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
