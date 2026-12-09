---
pr: 14142
title: "fix(teammate): never ask the owner for their zone when Macro can't be read"
date: 2026-12-05
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/context/owner-time-zone.ts"
  - "packages/teammate/behavior/agent/pi/time.ts"
  - "packages/teammate/behavior/prompt/current-time.ts"
  - "packages/teammate/behavior/context/index.ts"
  - "packages/teammate/behavior/context/test/settings.test.ts"
  - "packages/teammate/behavior/agent/pi/test/pi.test.ts"
  - "packages/teammate/PROMPTS.md"
severity: user-facing
source: written
---

# fix(teammate): never ask the owner for their zone when Macro can't be read

[#14142](https://github.com/macro-inc/macro/pull/14142), merged 2026-12-05.

## Symptom

On dev, runtime 4.0.27 (#13511) went out while the backend route
`GET /auth/team_agents/me/owner_time_zone` was still deploying. Its prompts
told the agent that Macro doesn't know the owner's zone and to ask them, even
though the owner's zone was set.

## Root cause

`ownerTimeZone().current()` caught a failed read and, with no earlier answer,
returned `undefined`. That is the same value as Macro answering "no zone", so
`currentTime` picked the ask text (`current-time-unknown.md`).

## Fix

`current()` now throws `OwnerTimeZoneUnavailable` when the read fails and Macro
has never answered. The time hook then renders the time in UTC alone, with no
ask. Only a successful "no zone" answer is unknown. Each read records a span
outcome of `known`, `none` or `unavailable`.

## How it was found

A read-only check of the dev teammates after the runtime release: the runtime
was rolling, but there were no spans for the route and the backend deploy was
still running.

## Prevention

Unit tests for a 404 before any answer, a "no zone" answer and a 503 after an
answer, plus a prompt test that the unavailable case never asks. The runtime
releases on its own schedule, separate from backend deploys, so a new route can
be missing when the runtime first reads it. Treat a failed read as unavailable,
never as an answer.

## Prior art

None found in `postmortems/` for the teammate runtime's time zone. The code
came in with #13511.
