# Computer: what happens to the agent's computer that it didn't do

Take-overs and hand-backs of the agent's screen (by a person, in Macro's
screen view), the CAPTCHA solver borrowing its browser, and its browser's
dialogs, tabs and downloads are `computer.*` events of the runtime
(`events.ts`, one `ComputerEvent` type, each rendered from a `.md` beside it).

## Flows

1. **Harness events.** `events/sources/computer.ts` pulls
   `GET /brain/computer/events?wait_ms=25000` through the agent's relay (which
   holds the agent's key and keeps this one route open past Bun's idle
   timeout). Each pulled event carries the harness's `traceparent`; the
   handler's span `agent.computer.event` is its child. Each event is
   acknowledged (`POST …/ack`) only after every handler finished it, so
   delivery is at least once; the handler skips an id it has handled. One
   that can't be read is acknowledged and logged; one with no id comes back
   when the harness's claim lapses. A failed pull backs off 1 s → 30 s.
2. **Telling the runs.** Every running wake (`steer/running.ts`) is left a
   note (`notify.ts`), shown after its next tool call. A hand-back that
   carries a note from the person, when no task's run was there to act on it,
   wakes the agent with it (span `agent.computer.wake`).
3. **The solver.** `solveCaptcha` tells the other running wakes when it takes
   and gives back the browser (span `agent.computer.solver_note`).
4. **Browser v2.** Its dialog, tab and download events have their shapes
   here; Browser v2 returns them in the next step's result.

The agent no longer marks its model requests `x-macro-agent-loop`, so the
gateway never rewrites them.
