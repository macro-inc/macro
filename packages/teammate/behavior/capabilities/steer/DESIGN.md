# Steer: reaching a job that is already running

A job handed over with `doLater` runs in a wake of its own. Anything that
happens meanwhile (a message in the job's thread, a change to the computer
it holds) reaches it as a **note**, shown to its wake after the next tool
call. A job's wake is found by the request it is asked, not by the event
that started it, so this stays right if jobs come to run side by side.

## Pieces

- `notes.ts`: notes for one job, one file each under
  `state/run/steer/notes/<jobId>/`. Written whole, then renamed into place;
  taken by renaming first, so two takers (the hook after a tool call, and a
  script's `checkMessages`) never both get one. Kept by job, not by wake: a
  job that stops on a blocker, or is cut off by a restart, reads them in its
  next run. A note a job finished without is moved to `orphaned/<jobId>/`,
  never dropped.
- `running.ts`: one file per running wake (`running/<wakeId>.json`), with the
  job it runs, if it is a job's run. The event behind a job's run doesn't
  name the job, so a job's run is known by its request: the job runner files
  the job under a digest of the request it is about to ask
  (`running/jobs/<sha256>.json`, `expect`), and the wake asked that request
  records the job as its own as it starts (`expected`).
- `deliver.ts`: renders the notes of a wake's job (`notes.md`, `note.md`) in
  the trace of whoever left the first one (span `agent.note.deliver`).
- `index.ts`: `steerJob` (a reply run passes a message on), `checkMessages`
  (a script reads its job's notes), `runningJobs`.

## Flows

1. The runner (`events/handlers/later.ts` `runJob`) files the job under its
   request, wakes, and removes the filing when the wake ends (span attribute
   `agent.job.steerable`). The wake records itself as it starts
   (`agent/pi/index.ts` → `running.started`) and goes as it ends.
2. After each tool call of the run, Pi's `tool_result` hook takes its job's
   notes and adds them at the end of that call's result.
3. A reply in a running job's thread is left for the job by the chat
   listener (`events/handlers/chat.ts`); after 60 s untaken, a reply run
   answers too. Anything else about a running job goes through the reply
   run's `steerJob`.
4. A job that finished (done or failed) with messages unread: they are set
   aside and answered by an internal job (no Macro task) of their own where it
   reported back (`answerOrphans`, `events/handlers/steer.ts`, span
   `agent.note.orphaned`). A job waiting on a person keeps them for its next
   run.
5. At the agent's start, before any wake (`agent.start.steer`), the records
   of an earlier process's wakes go: they are not running. Notes stay.
6. A note telling a running job to stop (from its owner, or whoever asked)
   is acted on by the job's own wake: `notes.md` tells it to call
   `cancelJob` for its job, `by: 'owner'`, as its last step. Nothing in code
   matches words. A job called off answers no orphans: its unread notes are
   set aside (`orphan`) and no run is started for them.

## Cancelling a job

`cancelJob` (`later/index.ts`, `later/cancel.ts`) works from any process; a
script's or a call's sends it over the relay to the agent's process
(`/local/jobs/cancel`), which owns every run.

- No run going (queued, blocked, paused, or a run a restart cut off): the
  digest is `cancelled` at once and never runs; answer `notRunning`.
- Running here: the cancel is recorded on the digest (`cancel`: by, note,
  at), then the job's wake (`running.job`) is stopped through the stop the
  Pi brain registered for it (`WakeStops` on the steer ports;
  `stop('cancelled')`, `session.abort()`). A wake that hasn't registered
  yet checks the digest right after it does (`calledOff` in `index.ts`) and
  ends before its prompt. The wake ends `failed` for reason `cancelled`
  (`cancelledWake`), which failure telemetry and spans don't count
  as a fault; the runner settles the job from the digest's `cancel`, never
  from the error. The cancel waits up to `cancelWaitMs` (10 s, on the
  clock's `sleep`) for that: `cancelled` if it ended so, `alreadyFinished`
  if it gave its final word first (that word stands and the cancel is
  dropped), `stopping` if it is still ending (it ends cancelled when it
  does).
- The job's own wake calling itself off (its wake id, sent with the
  request, is the wake running the job): answered `stopping` as soon as the
  abort is sent, since the wake's script is waiting on the answer.
- Done, failed or cancelled already: `alreadyFinished`, nothing changes.

The run's end is the ordinary one: timer stopped, steering filing removed,
the pool's place (and the computer) freed, the Macro task `canceled` by the
next sync, nothing posted and no wake started. The work log gets one line
saying who stopped it (`later/cancelled*.md`); the name a call's cancel
carries goes only there and in the digest, never on a span
(`agent.job.cancel`: task id, by, outcome, wait ms, self, reached). A digest still
running with a `cancel` after a restart ends cancelled in recovery.

## Limits

- A note is shown after the run's next tool call: a run inside one long call
  sees it only when that call ends.
- The 60 s fallback is a one-shot schedule, so it outlives a restart; it
  fires late if the agent was down when it was due.
