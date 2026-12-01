# Brain migrations

A teammate's brain is its own git repository (`crates/agent_git`, seeded from
`packages/starter-agent`). The template only shapes new brains; existing ones
keep whatever they were born with plus what the agent changed itself. Brain
migrations bring existing brains up to date: numbered Python files that edit a
brain's repository, applied server side and recorded per brain.

## When to use one

| Change | Mechanism |
| --- | --- |
| Code the teammate runs (`packages/teammate`) | A runtime release |
| Files in every existing brain (`AGENT.md` wording, a config key, a state layout) | A brain migration, plus the same change in `packages/starter-agent` |
| One brain, by its own judgement | The agent's own self-change |

## Layout

```
teammate-migrations/
  0001_example_name.py          # or 0001_example_name/migrate.py
  0002_rename_screen_key/
    migrate.py
    test/<case>/before/...      # a brain's files before
    test/<case>/after/...       # and after
```

- The number is the order; ids never change and gaps are not refilled.
- `migrate.py` defines `TITLE: str` and `apply(repo: pathlib.Path) -> bool`
  (whether it changed anything). It must be idempotent: running it on its own
  output changes nothing. Standard library only.
- `test/` cases are compared byte for byte. Every migration is also run on the
  freshly rendered template and must change nothing there: the template and
  the migrations agree, so a new brain needs no migrations.

## Running

The runner lives in `crates/agent_git` (the migrations are embedded at build
time, like the template) and runs in `agent_harness_service`, so it works
while the teammate's computer sleeps and never touches its checkout:

1. Clone the bare repository into scratch disk (not EFS).
2. For each embedded migration with no `applied`/`skipped` row for this brain,
   in order: run `python3 -I runner.py <migration> <worktree>` with a cleared
   environment (no `APP_SECRETS_JSON`), the worktree as the only writable
   path, a timeout and a process-group kill. `runner.py` installs a
   `sys.addaudithook` that refuses sockets, subprocesses and writes outside
   the worktree. Migrations are reviewed repository code; the hook catches
   mistakes, it is not a boundary against hostile code.
3. A change becomes one commit, `migration 0002: <TITLE>`, authored by
   `Macro migrations`, with a `Macro-Migration: 0002` trailer. No change is
   recorded `skipped`. A failure stops this brain's sequence and is recorded
   `failed` with the error; later migrations wait.
4. Under the repository lock (`PgRepoLock`), `update-ref main <new> <old>`.
   If the agent pushed meanwhile, start over from step 1 (bounded retries).
   The agent's committer `pull --rebase`s onto it like any upstream commit; a
   conflict takes its existing rebase-conflict path.
5. Rows are written after the ref moves.

Table `teammate_repo_migration` (MacroDB): `agent_user_id`, `migration_id`
(int), `status` (`applied | skipped | failed | reverted`), `commit_sha`,
`error`, `applied_at`, `applied_by` (operator or rollout); primary key
`(agent_user_id, migration_id)`; cascades with `agent_repos`.

Revert is `git revert` of the recorded commit through the same path, recorded
`reverted`; a revert that conflicts fails loudly.

## Commands

- `agent-git-migrate apply <agent_user_id>`: bring one brain up to date.
- `agent-git-migrate dry-run [--sample N]`: run on clones, print diffs, write nothing.
- `agent-git-migrate rollout --batch N`: every brain, in batches; halts on
  the first batch with a failure.
- `agent-git-migrate revert <agent_user_id> <migration_id>`.

Each calls an internal-key endpoint on `agent_harness_service`
(`/internal/repos/{id}/migrations/...`), like `voice`.

## Later (PR 2)

- Rollout by release channel: a runtime release can require brain migrations
  `>= N`; the rollout operator applies them before updating the computer
  (coordinate with the release channel work).
- Each migration commit shows in the teammate's Activity with Revert, like a
  self-change (coordinate with the work log).

## Guardrails

- Repository files only: never `packages/teammate`, never `secrets/` or SOPS
  files (the runner refuses a diff touching them).
- Keep `AGENT.md` edits minimal: the agent owns that file and its own edits
  must survive.
- Every run is a `agent_git.migration` span (brain, migration id, outcome).
