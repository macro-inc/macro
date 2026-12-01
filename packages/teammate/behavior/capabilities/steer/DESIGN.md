# Steer: reaching a run that is already working

A task handed over with `doLater` runs in a wake of its own for up to two
hours. Anything that happens meanwhile (a message about the task, a change to
the computer) reaches it as a **note**.

## Pieces

- `notes.ts`: notes for one wake, one file each under
  `state/run/steer/notes/<wakeId>/`. Written whole, then renamed into place;
  taken by renaming first, so two takers (the hook after a tool call, and a
  script's `checkMessages`) never both get one. A note its wake ended without
  is moved to `orphaned/<wakeId>/`, never dropped.
- `running.ts`: one file per running wake (`running/<wakeId>.json`), with the
  job it does (`jobOf`, from the task's firing). Written by the agent's
  process as a wake starts, removed as it ends; read by any process.
- `deliver.ts`: renders a wake's notes (`notes.md`, `note.md`) in the trace of
  whoever left the first one (span `agent.note.deliver`).
- `index.ts`: `steerJob` (a reply run passes a message on), `checkMessages`
  (a script reads its run's notes), `runningJobs`.

## Flows

1. A wake starts: `agent/claude.ts` records it (`running.started`). It ends:
   the record goes and untaken notes are set aside (`notes.orphan`).
2. After each tool call of the run (not a subagent's), the hook takes the
   wake's notes and returns them as `additionalContext`.
3. A reply in a running task's thread is left for the task by the chat
   listener (`events/handlers/chat.ts`); after 60 s untaken, a reply run
   answers too. Anything else about a running task goes through the reply
   run's `steerJob`.
4. Messages a task's run ended without reading are answered by a task of
   their own (`answerOrphans`, `events/handlers/steer.ts`).
5. Computer events (`capabilities/computer`) leave a note for every running
   wake.
6. At the agent's start, before any wake (`agent.start.steer`), records and
   notes of an earlier process's wakes go: they are not running.

## Limits

- A note is shown after the run's next tool call: a run inside one long call
  sees it only when that call ends.
- A restart loses the chat listener's 60 s fallback timer; the message stays
  in the chat queue and is answered after the restart.
