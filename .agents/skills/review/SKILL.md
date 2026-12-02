---
name: review
description: Check and review a diff before it is pushed or handed off — runs the checks that apply to the changed files (directory AGENTS.md Checks sections, matching .agents/rules, area defaults) and reports pass/fail/skipped, then runs the risk reviews the diff needs (query-review, migration-review, cache-query-review, or a general review). Use before every push to a PR, before saying work is done, and when asked to review, audit or verify a change.
---

# Review

Two parts, both on every PR pass: the **checks** (tests, lint, rules: does the
change do what the repository requires?) and the **risk reviews** (what does it
do in production, at real table sizes, during a rolling deploy, when a page
fires it again and again?). Neither replaces the other.

Delegate the checks to the `auditor` subagent when it is available, passing the
base, so command output stays out of your context. Delegate the database
reviews to `db-reviewer` the same way.

## 1. The diff

```sh
base_ref=origin/main                       # for a stacked PR, the branch it is based on
base=$(git merge-base HEAD "$base_ref")
{ git diff --name-only "$base"; git ls-files --others --exclude-standard; } | sort -u
git diff "$base" HEAD -- '*.rs' '*.sql' | grep -nE '^[+-].*(sqlx::query|query_as|query_scalar|query_file|QueryBuilder|push_bind|\.push\()' | head
```

Review commits, which are what a push sends. Pass the same base to every step.

## 2. Checks

For every changed file, collect:

- **Directory guides.** Each `AGENTS.md` from the file's directory up to the
  root: its `## Checks` section, and the root guide's "Before handing off".
- **Rules.** Each `.agents/rules/` file whose `paths:` globs match, plus rules
  with no `paths:`. Every bullet is a requirement to verify against the diff; a
  `Check:` line is a step to run.
- **Area defaults**, when no guide gives a more specific command:

| Changed | Check |
| --- | --- |
| Any | `just check` |
| Any commit or PR | `just pr-privacy` (with `PR_TITLE` and the body file when a PR exists), then reread against the `git` skill's Privacy section |
| Rust in a package | `cargo test -p <package>` (SQLX_OFFLINE unset), `cargo fmt --all -- --check`, `just clippy` |
| `sqlx::query!` or migrations | `.sqlx/` regenerated and committed |
| `Cargo.toml` | `cargo x deps --check` |
| `apps/web` | `bun run check` and `bun run test` for the touched features, in `apps/web` |
| User-visible web behavior | Exercised in a browser; `docs/agent-guide` updated if routes, editors, AI surfaces, or composer changed |
| `infra/` | `bun run --cwd infra check`; no deploy was run |
| New flow, cross-service call, queue, or background job | Instrumented per the observability rule; trace verified in Tempo, or listed as not verified |
| Any behavior, API, name, or workflow change | Every doc that mentions it is updated (grep the changed names) |
| Config, env vars, service URLs | Every copy and Doppler step in the config rule is done or listed as a follow-up |

Deduplicate; one command per package. Run each; judge rule bullets no command
covers from the diff. Don't stop at the first failure.

## 3. Risk reviews

Run every row that matches, not just the first:

| The diff changes | Run |
| --- | --- |
| SQL that runs in a service: `sqlx::query*!` call sites, `.sqlx/` entries, `QueryBuilder` or other assembled SQL, Soup or GraphQL filters that become SQL, or a SQL function, view, or trigger that queries call | [`query-review`](../query-review/SKILL.md) |
| A caller of an existing service query: a new loop around it, a new page or job that fires it, or a wider scope (one user → a team, one item → a list) | [`query-review`](../query-review/SKILL.md) |
| A file under a `migrations/` directory | [`migration-review`](../migration-review/SKILL.md), and `query-review` for any function, view, or trigger it defines |
| A query against the on-device cache engine: cache-turso SQL, a web live query, filter, keyed read or search, a hook that builds the IDs or filter one reads, or a list that renders its results | [`cache-query-review`](../cache-query-review/SKILL.md) |
| Nothing above | A general review by a reviewer that did not write the diff: [`qc`](../qc/SKILL.md), or the review your session already runs before a push |

`query-review` checks the plan the [`query-writing`](../query-writing/SKILL.md)
skill had the author record; a changed service query without one is not ready.
Start every reviewer from the diff, not from your explanation of it.

| Severity | Before pushing |
| --- | --- |
| `block`: can overload or lock the database, or break deployed code | Fix it, then rerun the review on the fix |
| `fix`: wasteful or fragile at real size, but bounded | Fix it, or justify it in the PR body |
| `note` | Nothing required |

A finding is closed by a code change or by evidence, never by rewording; "fast
locally" on an empty table is not evidence. The database reviews' table goes in
the PR body under `## Database review`, the cache query review's under
`## Cache query review` (see the `git` skill).

## 4. Report

One table for the checks, failures first, then the review findings:

| Result | Check | Source | Evidence |
| --- | --- | --- | --- |
| fail | `cargo test -p calendar_service` | area default | 2 failed: `sync::tests::…` |
| pass | Decorator reserves its height | `web/lexical-nodes.md` | `Foo.tsx:40` sets `aspect-ratio` |
| skipped | Browser check | root guide | No browser in this environment |

A check is `pass` only if it ran or was verified now. Explain every `skipped`.
Don't call the work done while anything fails or a `block` is open.
