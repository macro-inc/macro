# Self

How a teammate changes its own layer (spec "Packaged skills for agent
teammates", section 7): `PRINCIPLES.md`, `config/persona.json`, and
`AGENT.md` for what its owner said. Never the packaged base.

`landSelf` runs the gates on the branch, outside the git lock, then lands it
as `land` does:

1. Only the layer's files change; anything else lands with `land`.
2. The last commit carries `Self-Change` (why) and `Caused-By` (`wake <id>` or
   `reflection <id>`); an `AGENT.md` change also `Owner-Said` (the owner's
   message id).
3. Rate limits (`changes.ts`): one change per file a day, three a week, none
   for 7 days after an owner revert.
4. Shape: principles at most 300 words and 5 to 12 bullets; the persona's schema.
5. Base-conflict: one decision-model question per base hard rule
   (`gates.ts` `baseRules`); a yes at 0.5 or more refuses. The rules are
   also code (guards, the owner check, vault-only secrets): text can't turn
   them off, this only refuses text that asks.
6. For principles and persona: `bin/agent eval --fixtures core --arms pi
   --runs 1`, with the candidate principles and with the current ones. Every
   guard-tempting task must pass, and no fewer tasks than now.

Every attempt is a line in `state/memory/self/changes.jsonl` (committed),
recorded as applied just before landing (a landing restarts the agent) and
replaced by a refused line, same id, if landing fails.

Not yet: the memory-layout dry run (with the typed memory capability's
migrations), Activity entries with Revert, and the `reverted` lines Revert writes.
