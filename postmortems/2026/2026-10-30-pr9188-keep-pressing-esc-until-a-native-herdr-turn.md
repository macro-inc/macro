---
pr: 9188
title: "fix(macrod): keep pressing Esc until a native Herdr turn actually stops"
date: 2026-10-30
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): keep pressing Esc until a native Herdr turn actually stops

[#9188](https://github.com/macro-inc/macro/pull/9188), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Pressing Stop on a coding-agent session served by macrod's native Herdr
integration ended the turn in Macro, but the agent kept running on the
machine. Task: MACRO-01a18468-165c-71d5-b6fc-aeb8102f4755,
https://macro.com/app/task/01a18468-165c-71d5-b6fc-aeb8102f4755

The cancel itself does reach macrod: the harness sends ACP `session/cancel`
over the runtime socket, macrod relays it to `macrod herdr-acp`, and the
adapter presses Esc in the agent's Herdr pane. The bug is that one press is
not enough. With Claude Code's vim editor mode on, the first Esc only leaves
insert mode. The adapter pressed once, waited a second, and answered the
prompt with `stopReason: cancelled` anyway, so Macro showed the turn stopped
while the agent kept going.

Reproduced on this machine by driving `macrod herdr-acp` over ACP against a
real Claude Code TUI: after `session/cancel` the prompt answered `cancelled`
within 2 s, but Herdr still reported the agent `working` 20 s later. A
second Esc interrupted it at once.

## Fix

```
Stop -> harness session/cancel -> macrod relay -> herdr-acp
  before: Esc once, sleep 1s, answer "cancelled"
  after:  Esc, poll Herdr status (4 x 250 ms); repeat up to 3 presses
          stopped     -> answer "cancelled"
          still busy  -> keep following the turn to its real end
```

- `interrupt` presses Esc until Herdr reports the agent left `working` or
  `blocked`, at most three times. It never presses after the agent stops,
  because Esc at an idle Claude Code prompt opens its rewind menu.
- It runs for both Macro-sent prompts (`follow`) and native turns Macro only
  observes (`cancel` with no prompt in flight).
- If the agent is still busy after three presses, macrod doesn't claim
  `cancelled`. It logs a warning and keeps streaming until the turn really
  ends, so Macro and the machine agree.
- New span `macrod.herdr.interrupt` records the press count and whether the
  agent stopped.

Decisions made without a reviewer:

- **Offline macrod:** no code change. When the runtime socket closes, the
  harness already ends the session's turn (`SessionStopped`). A later Stop
  returns at once: either "disconnected", or the command is forwarded to
  the replica that holds the harness. Nothing waits on the missing machine.
  A native Herdr TUI that outlives macrod is stopped by the next Stop after
  macrod reconnects: the session rebinds, `session/load` restores its native
  id, and the observed-turn path interrupts it.
- **Plain ACP agents** (anything other than `herdr-acp`) already get
  `session/cancel` verbatim from macrod's line relay. When the socket closes,
  the agent's whole process group is killed, so nothing is left running.

## How it was found

_not recorded_

## Prevention

- New regression test
  `a_cancelled_turn_presses_esc_until_the_native_agent_stops`: a fake Herdr
  that, like vim mode, only stops after the second Esc. It failed before the
  fix (one press, `cancelled`) and passes now.
- `cargo test -p coding_agent_worker` and `just check`.
- Live, on a Herdr host with Claude Code in vim mode, using a logging shim
  around `herdr`:
  - Macro-sent prompt running `timeout 90 tail -f /dev/null`: two Esc
    presses, Claude shows "Interrupted", Herdr reports `done`, and the
    prompt answers `cancelled`.
  - The same turn typed straight into the TUI and cancelled through the
    observed-turn path: two presses, then `done`.

Macro task: MACRO-4280

## Prior art

_not recorded_
