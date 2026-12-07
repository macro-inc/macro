# Brain migrations

A teammate's brain is its own git repository (`crates/ai/teammates/agent_git`, seeded from
`packages/starter-agent`). The template only shapes new brains; existing ones
keep whatever they were born with plus what the agent changed itself. A brain
migration is a numbered change the teammate runtime suggests to its own
brain. The teammate asks its owner first, then applies it, adapts it to its
brain, or declines it. Nothing is forced.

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

Migrations ship inside the runtime package, so a runtime update brings them.
The folder number is the order (`01`, `02`, … `100`); numbers never change.

```markdown
---
number: 2
title: 'config/screen.json: rename "size" to "resolution"'
why: The runtime reads "resolution" from 0.3 on and ignores "size".
owner_message: >-
  The new runtime renames one key in my screen settings, "size" to
  "resolution". Nothing else changes. May I make the change?
touches: [config/screen.json]
ask_owner: true              # optional, defaults to true
reversible: true             # git revert of its commit undoes it
---

Your screen settings name their size `size`; the runtime now calls it
`resolution`. This renames the key and keeps its value.
```

- `owner_message` is the message the agent sends its owner, or adapts; the
  agent also tells the owner whether it is `reversible`. When the agent
  decides one itself (`ask_owner: false`, applied or declined with no
  `decidedBy`), the runtime DMs the owner instead: the `owner_message` of
  one that changed the brain, or the reason for a decline. Answers go into
  an outbox under the agent's run state, so one made by `bin/agent` in the
  wake's shell counts too; the agent's process sends them as one DM when the
  migrations wake ends and at each migrations check
  (`capabilities/migrations/tell.ts`). Write it so it reads as done, for
  that case.
- `main.ts` exports `apply(repo: string): Promise<boolean>` (whether it
  changed anything). It must be idempotent, change only paths in `touches`,
  and import only `node:` modules and files in its own folder.
- `bun run check` in `packages/teammate` checks every migration: the
  manifest, each `test/` case byte for byte, that only `touches` changed, that
  a second run changes nothing, and that it changes nothing on a freshly
  rendered starter template.

## In the brain

The template ships `MIGRATIONS.md` (how this works, for the agent) and an
empty `.migrations/`. A brain records a migration only when the agent answers
it: `.migrations/02/MIGRATION.md` is the runtime's manifest plus the answer,
next to the `main.ts` it ran.

```yaml
status: applied              # applied | adapted | declined | failed
decided_at: 2026-12-02T10:00:00Z
decided_by: macro|owner@…   # or "agent"
reason: null                 # why it declined or failed
commit: 3f2a…                # the commit that applied it
```

A migration in the runtime with no record in the brain is pending.

## Flow

```
 runtime update (or any boot), and once a day
        │
        ▼
 teammate: compare the runtime's .migrations with the brain's
   pending = no .migrations/NN/MIGRATION.md in the brain
   due     = never raised, or (ask_owner) owner last asked ≥ 7 days ago,
             or (not ask_owner) raised ≥ 1 day ago
   → one event migrationsAvailable {pending: [{number, title, why,
     ownerMessage, askOwner, touches, path, askedOwnerAt?, askOwnerNow}]}
   (askedOwnerAt is the agent's own state, not the brain record; the
    handler sets it for the items it asks the agent to raise with the owner)
        │
        ▼
 the agent, guided by MIGRATIONS.md and the wake's prompt
   askOwnerNow → send (or adapt) owner_message; act on the answer
   then:
     bin/agent applyMigration {number}       copies the folder into the
        brain, runs main.ts, commits "migration 02: <title>" (trailer
        Macro-Migration: 2), records applied, or adapted when the brain's
        main.ts differs from the runtime's; a throw or a change outside
        touches is undone and recorded failed; while the agent has
        uncommitted changes in touches it doesn't run and answers
        refused: uncommitted-changes with the files (its own to commit
        first; nothing is recorded)
     bin/agent stageMigration {number}       copies it without running, to
                                             edit main.ts first (adapt)
     bin/agent declineMigration {number, reason}
        │  push
        ▼
 agent_git, after every accepted push (beside the job index)
   reads .migrations/*/MIGRATION.md frontmatter on main → teammate_repo_migration
```

## Table

`teammate_repo_migration` (MacroDB), primary key
`(agent_user_id, migration_id)`, deleted with its `agent_repos` row. It indexes
the brains' records, so a lost write heals on the next push; no row means not
answered.

| Column | |
| --- | --- |
| `agent_user_id`, `migration_id` | the brain and the number |
| `status` | `applied`, `adapted`, `declined`, `failed` |
| `decided_at`, `decided_by`, `reason`, `commit_sha` | from the record |
| `manifest_blob` | the record's git blob, so a push re-reads only what changed |
| `indexed_at` | |

## CLI

`cargo run -p agent_git_cli --bin brain-migrations -- --env <dev|prod>
--internal-api-key-file <path> <command>` reads the selected deployment. Use
the internal key for that deployment. The command uses the fixed agent git
service URL selected by `--env`. Existing `ENVIRONMENT` and
`OVERRIDE_AGENT_GIT_SERVICE_URL` settings leave that selection unchanged.

- `status <agent>` prints one teammate's answers as JSON.
- `unanswered <NN> [--limit N]` prints one ID per line for teammates who haven't answered.

There is no server-side request or remind: the runtime raises pending
migrations itself.

## Guidance to the agent

`MIGRATIONS.md` and the event's prompt say:

- A migration is the runtime's suggestion for keeping your brain in step with
  it. You decide; nothing runs unless you run it.
- When `ask_owner` is true (the default), ask your owner first with the
  `owner_message`, sent as it is or adapted. Don't ask again within a week;
  act when they answer.
- Read `main.ts` before running it. If your brain differs from what it
  expects, stage it, edit `main.ts`, then apply it; the outcome is `adapted`.
- Decline with a reason when it would undo something your owner wants.
- Write the record only through `applyMigration` and `declineMigration`.

## Later

- Each migration commit shows in the teammate's Activity with Revert, like a
  self-change; reverting is `git revert` of `commit` (when `reversible`).
- The `brain-migrations` skill (`.agents/skills/`), and the first real
  migration when a brain's layout next changes.

## Guardrails

- No silent or forced migrations: the runtime only suggests.
- A migration changes only its `touches`: never `packages/teammate`, never
  `.migrations/`; `applyMigration` refuses a run that changed anything else.
- `applyMigration` runs `main.ts` in a child process with the brain as its
  working directory and a timeout; the brain is the agent's own, and the agent
  already has a shell there.
- An answer commits outside `state/` (the change, the record), so where the
  agent is supervised it restarts onto it once nothing runs, as onto a
  landing (`restartPending`; `agent.migration.restart_pending`). Until then
  it runs the behavior it booted with, and the guest's runtime updater
  refuses while that differs from HEAD.
- One `agent.migration` span per wake and one `agent_git.migration.index`
  span per index pass (brain, counts).
