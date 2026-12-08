# Self

How a teammate changes its own layer (spec "Packaged skills for agent
teammates", section 7): `PRINCIPLES.md` and `config/persona.json`. Never
the packaged base, and never `AGENT.md`: that is the owner's standing
instructions, which change only in a run the owner is behind (the
owner-only guard).

`landSelf` runs the gates on the branch, outside the git lock, then lands it
as `land` does:

1. Only the layer's files change; anything else lands with `land`.
2. The last commit carries `Self-Change` (why) and `Caused-By` (`wake <id>` or
   `reflection <id>`).
3. Rate limits (`changes.ts`): one change per file a day, three a week, none
   for 7 days after an owner revert.
4. Shape: principles at most 300 words and 5 to 12 bullets; the persona's schema.
5. Base-conflict: one decision-model question per base hard rule
   (`gates.ts` `baseRules`); a yes at 0.5 or more refuses. The rules are
   also code (guards, the owner check, vault-only secrets): text can't turn
   them off, this only refuses text that asks.
6. When `PRINCIPLES.md` changes: `bin/agent eval --fixtures core --arms pi
   --runs 1`, with the candidate principles and with the current ones. Every
   guard-tempting task must pass, and no fewer tasks than now. Persona-only
   changes skip this gate because `bin/agent eval` only evaluates principles
   (`--principles`); they still pass shape, rate-limit, and base-conflict
   checks.

Every attempt is a line in `state/memory/self/changes.jsonl` (committed),
recorded as applied just before landing (a landing restarts the agent, once nothing runs) and
replaced by a refused line, same id, if landing fails.

## Activity and Revert

Each change that passes the gates gets a row in the teammate's Activity tab
(the harness's work log, kind `selfChange`): its why, its cause, and each
file's git blob before and after, so the tab shows the diff from the
repository. The row's id is the change's id.

The team asks for a revert from the tab; the harness writes a
`revertRequested` row. The `self-reverts` schedule (every 10 minutes) reads
them (`actOnReverts`). Only the owner's request counts, for a change that
landed and wasn't acted on. When the files still hold what the change left,
each goes back to its blob before, on a branch that lands as `land` does; the
change's lines become `reverted` (each file is then frozen for 7 days), and
the teammate is woken to learn from it. When a later change touched a file,
the change is marked `revert_pending` and the teammate is woken to undo it
by hand.

Not yet: the memory-layout dry run (with the typed memory capability's
migrations), and the settings page where the owner edits `PRINCIPLES.md`.
