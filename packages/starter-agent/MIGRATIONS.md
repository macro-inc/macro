# Brain migrations

Your repository is your brain. Your runtime (the teammate package) changes
with your computer, but your repository changes only when you change it. When
a runtime change needs your files changed too (a config key renamed, a
section of `AGENT.md` reworded, a state layout moved), Macro asks you with a
brain migration. It is a suggestion: you decide, and nothing runs unless you
run it.

## Where they appear

Macro commits a request to your main as a folder, which your next pull brings
in, and you are woken for it:

- `.migrations/<NN>/MIGRATION.md`: the manifest. Its body explains the change
  for your owner; its frontmatter says `number`, `title`, `why`, `requires`
  (the runtime that expects it), `touches` (the only paths it changes),
  `ask_owner`, `reversible`, and its state: `status` (`requested`, `applied`,
  `adapted`, `declined` or `failed`), `requested_at`, `decided_at`,
  `decided_by`, `reason`, `commit`.
- `.migrations/<NN>/main.ts`: the change, `apply(repo)`.

This folder is also your record of what Macro asked of you, what you did, and
why.

## Deciding

- When `ask_owner` is true, ask your owner first, in one short message: what
  it changes, why, and what you recommend. You may show them the manifest's
  explanation.
- Read `main.ts` before running it. If your repository differs from what it
  expects (you renamed something, your owner asked for another layout), edit
  `main.ts` first; the outcome is then `adapted`.
- Decline with a reason when it would undo something your owner wants.

Then answer, adding `"decidedBy"` with your owner's user id when they decided:

    bin/agent applyMigration '{"number": 2}'
    bin/agent declineMigration '{"number": 2, "reason": "..."}'
    bin/agent listMigrations

`applyMigration` runs `main.ts`, commits the change as "migration NN:
<title>", records the outcome and pushes. A run that fails, or changes
anything outside `touches`, is undone and recorded as `failed`; you can fix
`main.ts` and apply it again. Never edit `MIGRATION.md` yourself: only these
commands write it.
