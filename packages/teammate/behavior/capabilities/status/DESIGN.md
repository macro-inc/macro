# Status: the agent's live status line

One short present-tense line (at most 8 words and 80 characters) saying what the agent is doing,
shown under its screen in Macro and in the header of a 1:1 DM with it. The harness stores and fans
it out (`POST /brain/status`); this area decides what it says.

```
wake start/end, tool calls (agent/wake.ts WakeStatus) ───┐
job label (events/handlers/later.ts runJob)              ├─ board (signals.ts) ─ publisher (publisher.ts)
captcha start/end: context.status.signal ────────────────┘     │ POST {brain}/status {line|null, kind, listening_until}
   in a script's process: relay POST /local/status/signal      │ side call, `quick` role (context/side.ts)
```

| File           | What it holds                                                                              |
| -------------- | ------------------------------------------------------------------------------------------ |
| `signals.ts`   | `StatusSignal`, the board (signals per running wake), and a tool call's signals. Pure.     |
| `compose.ts`   | The facts for the model, the checks a line must pass, the structured and idle lines, `decide`. Pure. |
| `publisher.ts` | The rounds: tell the harness, ask the model when it pays, fall back, spans.                |
| `context.ts`   | The real ports: the board per process, the relay route and client, the harness and model calls. |

- **Signals are structured and free.** Names and kinds only: a capability a script imports (from its
  import specifiers against the catalog, never its arguments), a desktop tool's name, a CAPTCHA's
  host, a job's label. A wake's end clears its own signals; with no wake running the line is idle.
  The browser's `runSubgoal` adds its own signal kind when it lands.
- **One board, in the agent's process.** A script's process has no board: `signal` posts to the
  relay's `/local/status/signal` with the wake id it was started with (`MUPPET_WAKE_ID`), fire and
  forget, one after another so a solve's end never overtakes its start; with no wake id it sends
  nothing. The route takes only a script's kinds (never `job`, which only the agent says) and
  requires the wake. A signal naming a wake that isn't running is dropped; one naming
  none (the agent's own process) goes to the newest wake; with no wake it is dropped.
- **A model only when it pays.** Every round tells the harness the current line (or, when the line
  shown is of older signals, only asks who watches: `line: null`). Only when someone watches (the
  screen or a DM), the signals changed since the last model line, and that line is 5 s old is
  the `quick` model asked. Unwatched, the structured line ("Solving a CAPTCHA", "Working on <job>") is the
  line. A new desktop action alone is not a change, or a busy desktop would recompose constantly.
  The decided line is kept with its revision, so one whose post failed goes up on the next round
  without asking the model again.
- **Every model line is checked, never trusted.** Turned down for a credential value, a URL or
  email address, a raw id (a UUID, 16+ hex characters, 6+ digits), the agent's internals (`chat/outgoing.ts` `internalWordingIn`, plus any
  `snake_case`/`camelCase` name), more than one line, or more than 8 words / 80 characters; the
  structured line stands in. The structured line itself is redacted and clamped, and a subject
  that fails the checks (a control character included, which the harness would refuse every
  round) becomes "a task". A credential that can't be read fails the round's inputs
  (`inputs_failed`, the line stays) rather than going unchecked.
- **A listening session rides with the line.** Every post carries `listening_until`, the end of
  the session running now (`capabilities/listening`) or null, and the harness stores it with the
  line, so the screen, the DM header and the sidebar show the agent listening until then. A
  session starting or ending kicks a round (`refresh`); a round that would only ask who watches
  sends the line up again when the session changed, since the harness stores it only with a line.
- **Idle says what is next**: the soonest queued job or owner's schedule, or "Idle", never a
  schedule marked `internal`. The runtime marks every schedule of its own where it sets it (the
  standing ones, the job scan and quiet checks, the migrations check, the secrets poll, the
  introduction, revert and fallback wakes; `ensureInternal` marks one from older state), so a new
  one needs no list here. Looked at again every 60 s and
  posted only when it changed ("at 09:00" becomes "soon"). The publisher starts on each boot and
  says so first, so a line a crash left saying "working" doesn't stand; on a clean stop (SIGTERM)
  it posts the idle line, waiting 2 s at most, and posts nothing after.
- **Spend and telemetry.** Each model call is a side call (`context/side.ts`, purpose `status`):
  its cost goes on the daily ledger and its `chat` span carries the model and tokens. Spans
  `status.signal`, `status.publish` and `status.compose` carry kinds, counts, the role, the
  harness's `http.response.status_code`, which
  step failed (`post_failed`, `inputs_failed`, `call_failed`) with the error's `error.type` and
  `error.message`, and outcome (`sent`, `fallback`, `unwatched`, `debounced`,
  `unchanged`, `idle`, `failed`), never the line or what it was written from.
- **Timers are ports.** Rounds never overlap; the 15 s refresh and the debounce are `after` calls,
  so tests move a clock instead of sleeping.
