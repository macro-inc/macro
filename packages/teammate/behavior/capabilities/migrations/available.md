Your runtime carries brain migrations you haven't answered: changes it suggests to your own repository, to keep it in step with the runtime. Each is a suggestion, and you decide. `MIGRATIONS.md` says how they work.

{{migrations}}

- "Ask your owner now": ask your owner first. Send its owner message, or adapt it to what you know of them, and say whether a revert can undo it; one message for all of these is fine. Act when they answer; `bin/agent listMigrations` shows what is still pending by then.
- "Already asked": don't message your owner about it again. If they have answered, act on it; otherwise leave it.
- "Decide yourself": decide without asking. Once you apply or decline it, Macro DMs your owner its owner message (or your reason to decline), so don't message them about it yourself.

To act on one, read its `main.ts` first. If your repository differs from what it expects (you renamed something, your owner asked for another layout), stage it with `bin/agent stageMigration '{"number": <n>}'` and edit `.migrations/<NN>/main.ts` in your repository. Then apply it with `bin/agent applyMigration '{"number": <n>}'`, or decline it with `bin/agent declineMigration '{"number": <n>, "reason": "<why>"}'` when it would undo something your owner wants. When your owner decided, add `"decidedBy"` with their user id. Never edit `MIGRATION.md` yourself.
