---
pr: 13823
title: "fix(teammate): keep a boot waiting while Macro is down instead of rolling it back"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/ENGINEERING.md"
  - "packages/teammate/behavior/capabilities/heartbeat/restart.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/restart.test.ts"
  - "packages/teammate/behavior/context/telemetry.ts"
  - "packages/teammate/commands.ts"
  - "postmortems/2026/2026-12-04-pr13823-keep-a-boot-waiting-while-macro-is-down-instead-of-rolling-it-back.md"
severity: user-facing
source: written
---

# fix(teammate): keep a boot waiting while Macro is down instead of rolling it back

[#13823](https://github.com/macro-inc/macro/pull/13823), merged 2026-12-04.

## Symptom

An agent whose computer booted while Macro was unreachable counted the boot as
failed. After three such boots on code it had just landed, the launcher rolled
its repository back to the last good commit, discarding a correct landing.

## Root cause

`markHealthy` gave chat a fixed 3-minute deadline to open its event stream and
complete a round trip to Macro, then threw. The agent's code was blamed for
Macro's outage: the start exited non-zero, and `agent-stopped` counted it toward
`max_failed_boots`. An earlier version also crashed outright on an unhandled
`me()` error at start. #11540 made that call retry, but the deadline remained.

## Fix

The deadline counts only while Macro's services answer `GET /health` (checked
every 15 s). While they don't, the boot keeps waiting, and the deadline starts
again once they answer. The start span records how many checks found Macro down.

## How it was found

Code reading after an earlier note that offline boots were rolled back.

## Prevention

Unit tests cover a boot that waits through an hour-long outage and becomes
healthy, a boot that never hears while Macro answers (it still fails), and the
health classification.

## Prior art

None found.
