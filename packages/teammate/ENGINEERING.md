# Engineering

How the agent's code gets changed and fixed. The charter
(`behavior/prompt/charter.ts`, with the owner's `AGENT.md`) is what the agent
does; `ARCHITECTURE.md` is how the code is laid out and the rules it keeps;
`README.md` is how it runs.

## Bugs

- A problem its owner reports is written down first, in
  `state/memory/shared/notes.md`, with their words and the date, before
  anything is fixed.
- Evidence, not impressions: ids, UTC times, the relevant log lines. Logs and
  recordings stay on this computer (`state/log/`, and your traces); cite paths.
- A fix counts when a test that reproduces the report is in the suite and
  passes, and it has been seen working live, the way it will be used. A
  change that only makes the symptom go away leaves the problem open.

## Code

- The rules for code are `ARCHITECTURE.md` ("Rules"). Read it before writing
  any. TypeScript on Bun, everywhere; shell only for the thin entry points in
  `bin/`.
- Fixtures that reproduce real reports sit in the area's `test/` folder,
  named for the bug.
- Recordings of people's voices never go in this repository, not even small
  fixtures; test audio is synthetic. `test/no-audio.test.ts` fails on any
  tracked audio file.
- `bun run check` is typecheck, tests and format. It must pass on the exact
  commit that lands, and `land` runs it in a fresh worktree of that commit
  under `.worktrees/`; a red check refuses and `main` doesn't move.

## Changes

- Never change code in the live checkout. Work on a branch from local `main`
  in a worktree under `.worktrees/`, and land with `land` once it is green.
  The agent's wakes commit its memory (`state/memory/`, `AGENT.md`) to `main`
  directly; code goes through `land`.
- Every commit on `main` pulls the remote's `main` with `--rebase`, then
  pushes. A pull that conflicts is aborted: the commits stay local, the owner
  is told once, and the next commit tries again.
- New code takes effect when the agent restarts. A landing leaves a restart
  pending (`state/run/heartbeat/restart.json`, so a crash doesn't forget it),
  and a supervised agent restarts itself onto it (the restart marker) once no
  wake, job or call is running: checked every minute, never within 10 minutes
  of the last restart, and after 30 minutes even if something still runs,
  logging what it cut off (`heartbeat/idle-restart.ts`). Landings made before
  one restart share its boot, so a rollback after failed boots takes them all
  back. A boot that comes up healthy (chat's stream open and Macro answering)
  records its HEAD as the last good one, which the supervisor rolls back to
  when boots keep failing. A boot that can't hear for 3 minutes while Macro's
  services answer their health checks exits as a failed one. While they
  don't, the boot keeps waiting and the 3 minutes start again once they do,
  so a Macro outage right after a landing never rolls a correct landing back.
  A broken `tsconfig.json` doesn't fail a boot (the
  script checker is made on first use), so it is never rolled back. Each
  process that makes a checker after it broke (a script, or the agent's first
  `describe`) fails until it is fixed; a checker the agent already made keeps
  the configuration it read. `bun run check` is what catches it before a land.
- An area keeps a short `DESIGN.md` next to its code where the why isn't
  obvious, so the next change doesn't repeat a dead end.
- Don't patch around a design that keeps failing; rewrite it, with tests
  first.

## Verification

Every live system needs a way to see what happened: a log you can read back
(`log.event`, JSON lines with an instant each) and a function that reports on
it. Build the way to see it before claiming a fix.
