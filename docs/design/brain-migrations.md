# Brain migrations

A teammate's brain is its own git repository (`crates/agent_git`, seeded from
`packages/starter-agent`). The template only shapes new brains; existing ones
keep whatever they were born with plus what the agent changed itself. A brain
migration is a numbered change Macro asks a teammate to make to its own brain.
The teammate decides: it usually asks its owner, then applies the migration,
adapts it to its brain first, or declines. Nothing is forced.

## When to use one

| Change | Mechanism |
| --- | --- |
| Code the teammate runs (`packages/teammate`) | A runtime release |
| Files in every existing brain (`AGENT.md` wording, a config key, a state layout) | A brain migration, plus the same change in `packages/starter-agent` |
| One brain, by its own judgement | The agent's own self-change |

## A migration

```
packages/teammate/.migrations/
  02/
    MIGRATION.md                # the manifest: YAML frontmatter + explanation
    main.ts                     # the code: apply(repo)
    test/<case>/before/...      # a brain's files before
    test/<case>/after/...       # and after
```

- The source lives in `packages/teammate`, so migrations version with the
  teammate release and its contract.
- The folder number is the order (`01`, `02`, … `100`); numbers never change
  and gaps are not refilled.
- `MIGRATION.md` is the manifest. Its body is the explanation the agent can
  show its owner; its frontmatter is the state:

```markdown
---
number: 2
title: 'config/screen.json: rename "size" to "resolution"'
why: The runtime reads "resolution" from 0.3 on and ignores "size".
requires: '>=0.3.0'          # teammate runtime that expects the new shape
touches: [config/screen.json]
ask_owner: true              # ask the owner before applying
reversible: true             # git revert of its commit undoes it
status: requested            # requested | applied | adapted | declined | failed
requested_at: 2026-12-02T10:00:00Z
decided_at:
decided_by:                  # the agent, or the owner who answered
reason:
commit:                      # the commit that applied it
---

Your screen settings file names its size `size`; the runtime now calls it
`resolution`. This renames the key and keeps its value.
```

  In the source, the state fields (`status` onward) are absent; Macro sets
  `status: requested` and `requested_at` when it asks, and the agent fills the
  rest when it answers.
- `main.ts` exports `apply(repo: string): Promise<boolean>` (whether it
  changed anything). It must be idempotent, touch only the paths in
  `touches`, and import only `node:` modules and files in its own folder.
- CI type-checks every migration, checks each manifest (fields, number equals
  folder, `touches` covers the cases' diffs), runs its `test/` cases
  (compared byte for byte), and runs it on the freshly rendered template,
  where it must change nothing.

```ts
// packages/teammate/.migrations/02/main.ts
import { readFile, writeFile } from 'node:fs/promises';

export const apply = async (repo: string): Promise<boolean> => {
  const path = `${repo}/config/screen.json`;
  const screen = JSON.parse(await readFile(path, 'utf8'));
  if (!('size' in screen)) return false;
  const { size, ...rest } = screen;
  await writeFile(path, `${JSON.stringify({ ...rest, resolution: size }, null, 2)}\n`);
  return true;
};
```

## In the brain

The template ships `MIGRATIONS.md` (how this works, for the agent) and an
empty `.migrations/`. A requested migration is its folder, copied into the
brain without `test/`: `.migrations/02/MIGRATION.md` and `main.ts`. The brain
is the record: the agent reads `MIGRATIONS.md` and `.migrations/` to know what
Macro asked of it, what it did, and why.

## Flow

```
 operator: brain-migrations request <agent> 02   (or rollout 02 --batch N)
        │
        ▼
 agent_harness_service · agent_git
   commit .migrations/02/{MIGRATION.md (status: requested), main.ts}
   to the brain's main (plumbing commit + update-ref compare-and-swap,
   like config/voice.json); row (agent, 2) = requested
   wake the teammate's computer (POST /internal/computers/agents/{id}/wake)
        │
        ▼
 teammate computer
   heartbeat sync pulls main → migrations source sees a manifest with
   status: requested → event migrationRequested {number, title, why, path}
   (replayable: rescanned from the repository on every boot)
        │
        ▼
 the agent, guided by MIGRATIONS.md and the wake's prompt
   ask_owner: true → one short message to its owner (what it changes, why,
   its recommendation); then, on the answer:
     bin/agent migrations.apply {number}
        runs main.ts on the brain; commits "migration 02: <title>"
        (trailer Macro-Migration: 2); then sets status applied, or adapted
        when main.ts was edited first, decided_at, decided_by, commit; pushes.
        A throw sets status failed with the error as reason.
     bin/agent migrations.decline {number, reason}
        │  push
        ▼
 agent_git, after every accepted push (beside the job index)
   reads .migrations/*/MIGRATION.md frontmatter on main → updates the rows
```

## Table

`teammate_repo_migration` (MacroDB), primary key
`(agent_user_id, migration_id)`, deleted with its `agent_repos` row. It indexes
the brains' manifests, so a lost write heals on the next push.

| Column | |
| --- | --- |
| `agent_user_id`, `migration_id` | the brain and the number |
| `status` | `requested`, `applied`, `adapted`, `declined`, `failed` |
| `requested_at`, `decided_at` | from the manifest |
| `decided_by`, `reason`, `commit_sha` | from the manifest |
| `manifest_blob` | the manifest's git blob, so a push re-reads only what changed |
| `indexed_at` | |

## CLI

`brain-migrations` (in `crates/agent_git`, internal key, one environment):

- `catalog`: the migrations this build carries.
- `status <agent>`: one brain's rows.
- `request <agent> <NN>`: ask one teammate.
- `rollout <NN> --batch N`: ask N more teammates that were never asked.
- `remind <NN> --older-than 7d`: ask again where it is still `requested`
  (a new `requested_at`, which fires the event again).

## Guidance to the agent

`MIGRATIONS.md` and the event's prompt say:

- A migration is Macro's suggestion for keeping your brain in step with your
  runtime. You decide; nothing runs unless you run it.
- When `ask_owner` is true, ask your owner first in one short message: what it
  changes (`touches`), why, and what you recommend. You may show them the
  manifest's explanation.
- Read `main.ts` before running it. If your brain differs from what it
  expects (you renamed something, the owner asked for another layout), edit
  `main.ts` first; the outcome is then `adapted`.
- Decline with a reason when it would undo something your owner wants.
- Change the manifest only through `migrations.apply` and
  `migrations.decline`.

## Later (PR 2)

- Rollout joins the runtime release channels: a release whose `requires`
  needs a migration asks for it first, and brains that have not answered are
  reminded.
- Each migration commit shows in the teammate's Activity with Revert, like a
  self-change; reverting is `git revert` of `commit` (when `reversible`).

## Guardrails

- No silent or forced migrations: Macro only commits the request.
- A migration touches only its `touches`: never `packages/teammate`, never the
  SOPS secrets file, never `.migrations/`; `migrations.apply` refuses a run
  that changed anything else.
- `migrations.apply` runs `main.ts` in a child process with the brain as its
  working directory and a timeout; the brain is the agent's own, and the agent
  already has a shell there.
- One `agent_git.migration.request` span per request and one
  `agent_git.migration.index` span per index pass (brain, numbers, outcome).

## The skill (PR 3)

`.agents/skills/brain-migrations/SKILL.md`, linked from `CLAUDE.md`: decide
migration vs release vs self-change; write `.migrations/NN/MIGRATION.md` and
`main.ts` (next number); change `packages/starter-agent` the same way; keep it
idempotent and inside `touches`; add `test/` cases; run the checks; request it
on a dev teammate; roll out. Examples: edit an `AGENT.md` section, rename a
config key, move a memory layout. PR 3 ships one real migration.
