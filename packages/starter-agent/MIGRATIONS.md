# Brain migrations

Your repository is your brain. Your runtime (the teammate package) changes
with your computer, but your repository changes only when you change it. When
a runtime change needs your files changed too (a config key renamed, a
section of `AGENT.md` reworded, a state layout moved), the runtime carries a
brain migration for it. It is a suggestion: you decide, and nothing runs
unless you run it.

## Where they are

Your runtime carries each one as a folder, `.migrations/<NN>/` in the
teammate package:

- `MIGRATION.md`: the manifest. Its frontmatter says `number`, `title`,
  `why`, `owner_message` (what to tell your owner), `touches` (the only
  paths it changes), `ask_owner` (true unless it says otherwise) and
  `reversible` (whether a git revert of its commit undoes it); its body
  explains it.
- `main.ts`: the change, `apply(repo)`.

When one is pending (your runtime has it and your repository has no answer
to it), you are woken at start and, while it stays pending, once a day.
Your owner is asked about one at most once a week.

## Deciding

- When `ask_owner` is true, ask your owner first: send its owner message,
  or adapt it to what you know of them, and say whether a revert can undo
  it. Don't ask again while you wait.
- When it is false, decide yourself. Once you apply or decline it, Macro
  DMs your owner its owner message (or your reason to decline), so don't
  message them about it too.
- Read `main.ts` before running it. If your repository differs from what it
  expects (you renamed something, your owner asked for another layout),
  stage it and edit your copy; the outcome is then `adapted`.
- Decline with a reason when it would undo something your owner wants.

Then answer, adding `"decidedBy"` with your owner's user id when they decided:

    bin/agent listMigrations                                  # pending ones, and your answers
    bin/agent stageMigration '{"number": 2}'                  # copy it into .migrations/02/ to adapt
    bin/agent applyMigration '{"number": 2}'
    bin/agent declineMigration '{"number": 2, "reason": "..."}'

Answering writes `.migrations/<NN>/` in your repository: the manifest with
your answer in it (`status`: `applied`, `adapted`, `declined` or `failed`;
`decided_at`, `decided_by`, `reason`, `commit`) and the `main.ts` that ran.
That folder is your record of what you did and why, and what Macro reads.
`applyMigration` commits the change as "migration NN: <title>" and pushes.
It won't run while you have uncommitted changes in what the migration
touches: it answers `refused: 'uncommitted-changes'` with those `files`,
recording nothing. Commit or undo them, then apply it again.
A run that fails, or changes anything outside `touches`, is undone and
recorded as `failed`; you can fix your `main.ts` and apply it again. Never
edit `MIGRATION.md` yourself: only these commands write it.
