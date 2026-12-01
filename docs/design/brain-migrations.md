# Brain migrations

A teammate's brain is its own git repository (`crates/agent_git`, seeded from
`packages/starter-agent`). The template only shapes new brains; existing ones
keep whatever they were born with plus what the agent changed itself. Brain
migrations bring existing brains up to date: numbered TypeScript files that
edit a brain's repository, applied server side and recorded per brain.

## When to use one

| Change | Mechanism |
| --- | --- |
| Code the teammate runs (`packages/teammate`) | A runtime release |
| Files in every existing brain (`AGENT.md` wording, a config key, a state layout) | A brain migration, plus the same change in `packages/starter-agent` |
| One brain, by its own judgement | The agent's own self-change |

## Layout

```
packages/teammate/.migrations/
  01/
    main.ts                     # exports title + apply(repo)
  02/
    main.ts
    test/<case>/before/...      # a brain's files before
    test/<case>/after/...       # and after
```

- The source lives in `packages/teammate`, so migrations version with the
  teammate release and its contract: a release that expects a brain shape
  ships the migration that makes it, and (PR 2) can require brain migrations
  `>= N`.
- Each brain carries its own record too. The template ships a short
  `MIGRATIONS.md` and an empty `.migrations/`; running migration `02` on a
  brain installs `.migrations/02/main.ts` into it in the same commit as its
  change (or alone, when it changed nothing). The agent reads `MIGRATIONS.md`
  and `.migrations/` to learn what was changed in it and how.
- The folder number is the order (`01`, `02`, … `100`); numbers never change
  and gaps are not refilled.
- `main.ts` exports `title: string` and
  `apply(repo: string): Promise<boolean>` (whether it changed anything). It
  must be idempotent: running it on its own output changes nothing. It may
  import only other files in its own folder; no remote, `jsr:` or `npm:`
  imports.
- `test/` cases are compared byte for byte. Every migration is also run on the
  freshly rendered template and must change nothing there: the template and
  the migrations agree, so on a new brain every migration is `skipped` (it
  only installs its folder).
- CI type-checks every migration (`deno check`) and runs its cases.

```ts
// packages/teammate/.migrations/02/main.ts
export const title = 'config/screen.json: rename "size" to "resolution"';

export const apply = async (repo: string): Promise<boolean> => {
  const path = `${repo}/config/screen.json`;
  const screen = JSON.parse(await Deno.readTextFile(path));
  if (!('size' in screen)) return false;
  const { size, ...rest } = screen;
  await Deno.writeTextFile(
    path,
    `${JSON.stringify({ ...rest, resolution: size }, null, 2)}\n`
  );
  return true;
};
```

## Runtime: Deno

The harness image already ships Deno (code mode runs programs with it, under
`DENO_BINARY`); it has neither Node nor Bun. Deno runs TypeScript directly
and its permissions deny by default, so the sandbox is flags, not a hook:

```
deno run --no-prompt --no-remote --no-npm --no-config --no-lock \
  --allow-read=<worktree>,<migration> --allow-write=<worktree> \
  runner.ts <migration>/main.ts <worktree>
```

No `--allow-net`, `--allow-run`, `--allow-env`, `--allow-ffi` or
`--allow-sys`: no network, subprocesses, environment or native code. The
process also starts with a cleared environment (no `APP_SECRETS_JSON`), a
timeout and a process-group kill, like code mode. The runner refuses writes
under `.git/` before committing anything.

## Running

The runner lives in `crates/agent_git` (migrations embedded at build time,
like the template) and runs in `agent_harness_service`, so it works while the
teammate's computer sleeps and never touches its checkout:

```
 operator / rollout
        │  POST /internal/repos/{agent}/migrations   (internal key)
        ▼
 agent_harness_service · agent_git
   1. read teammate_repo_migration rows → pending = embedded − done
   2. git clone the bare repo (EFS) → scratch disk; the brain's .migrations/
      must list exactly the done rows, else stop (they disagree)
   3. per pending migration, in order:
        deno run (sandboxed) runner.ts main.ts <worktree>
        install .migrations/02/main.ts
        git add -A → commit "migration 02: <title>"
                                 (author "Macro migrations",
                                  trailer Macro-Migration: 2)
        failure → stop; later migrations wait
   4. take the repo lock (PgRepoLock); re-read rows (another run may have won)
   5. git push scratch main → bare main  (fast-forward only = compare-and-swap)
        agent pushed meanwhile → not a fast-forward → back to 1 (3 tries)
   6. write rows; drop the lock
        │
        ▼
 teammate computer: its committer's next pull --rebase picks the commits up
 (a conflict takes its existing rebase-conflict path)
```

Dry run stops after step 3 and returns each migration's diff.

## Table

`teammate_repo_migration` (MacroDB), primary key
`(agent_user_id, migration_id)`, deleted with its `agent_repos` row:

| Column | |
| --- | --- |
| `agent_user_id` | the brain |
| `migration_id` | the number |
| `status` | `applied` (changed the brain), `skipped` (no change; only installed), `failed`, `reverted` |
| `commit_sha` | for `applied`, `skipped` and `reverted` |
| `error` | for `failed` |
| `applied_at`, `applied_by` | when, and `cli` or `rollout` |

A failed migration is retried on the next run; a reverted one is not
reapplied. The table and the brain's `.migrations/` must agree (`applied` and
`skipped` rows are installed folders); when they don't, the runner changes
nothing and reports the difference.

## CLI

`brain-migrations` (in `crates/agent_git`, internal key, one environment):

- `catalog`: the embedded migrations.
- `status <agent>`: one brain's rows.
- `apply <agent> [--dry-run]`: bring one brain up to date, or show the diffs.
- `rollout --batch N [--dry-run]`: brains behind, N at a time; halts on the
  first failure.
- `revert <agent> <number>` (PR 2).

## Rollout and revert (PR 2)

- Rollout joins the runtime release channels: a release can require brain
  migrations `>= N`, and the rollout operator applies them before it updates a
  computer, halting and paging like a runtime rollout.
- Revert is `git revert` of the recorded commit through the same
  clone/push path, recorded `reverted`; it removes `.migrations/NN/` with the
  change. A conflicting revert fails loudly.
- Each migration commit shows in the teammate's Activity with Revert, like a
  self-change.

## Guardrails

- Repository files only: never `packages/teammate`, never the SOPS secrets
  file, never `.migrations/` (the runner refuses a diff touching them; it
  installs `.migrations/NN/` itself).
- Keep `AGENT.md` edits minimal and additive: the agent owns that file and
  its own edits must survive.
- One `agent_git.migration` span per run (brain, migration numbers, outcome).

## The skill (PR 3)

`.agents/skills/brain-migrations/SKILL.md`, linked from `CLAUDE.md`:

1. Decide: migration vs runtime release vs self-change (the table above).
2. Write `packages/teammate/.migrations/NN/main.ts` (next number), change
   `packages/starter-agent` the same way.
3. Make it idempotent and minimal; never touch secrets or the package.
4. Add `test/` cases (before/after) for each shape a brain may be in.
5. `deno check`, the migration tests, then a dry run on dev brains.
6. Roll out; revert by number if it goes wrong.

Examples: edit an `AGENT.md` section, rename a config key, move a memory
layout. PR 3 ships one real migration.
