# Repository guide for coding agents

Macro is a document and collaboration app with a Rust backend and a web frontend.
This file is the shared entry point: `AGENTS.md` symlinks to `CLAUDE.md`. Edit
`CLAUDE.md` and preserve the symlink; do not maintain two copies.

## Start here

Unless the user says otherwise, before writing any code:

1. Read [CODING.md](CODING.md).
2. Find the affected app, service, or crate in the map below and read its
   `AGENTS.md`.
3. Read the task-relevant guides below, not every linked document.
4. Find the `*-pattern` skills that fit the change and follow their role model.
   If the change starts a new repeating shape, see the `pattern-pattern` skill.
5. Explore the code you will change and its callers until you know how it works.

Rules in `.agents/rules/` load when you touch matching files. Prefer them over
patterns in older code.

## Repository map

| Path | Contents |
| --- | --- |
| `apps/web/` | Web frontend; its own agent guide covers Bun, UI patterns, and browser verification. |
| `apps/`, `packages/` | Other apps and shared frontend packages. |
| `services/` | Deployable services and workers; Rust package names come from each `Cargo.toml`. |
| `crates/` | Reusable backend libraries, domain services, and adapters. |
| `crates/macro_db_client/migrations/` | MacroDB PostgreSQL migrations. |
| `infra/` | Deployment definitions and local infrastructure. |
| `packages/muppet/`, `packages/teammate/`, `packages/starter-agent/` | The hosted agent teammate runtime, in the root workspace: the muppet library, the teammate package (capabilities, prompts, charter), and the thin template each agent's repository starts from (`docs/design/agent-teammates.md`). |
| `tooling/` | Development tools, scripts, and imported `just` recipes. |
| `checks/` | Repository rules as Python scripts in `checks/checks/python/`, with tests, run by `just check` and CI. |
| `postmortems/` | One file per bug fix PR: symptom, root cause, fix, prevention, prior art; see [the format](postmortems/README.md). |
| `docs/` | Development guides, architecture, designs, runbooks, and the browser agent guide; see [the index](docs/README.md). |

## Where agent guidance lives

| Path | Contents |
| --- | --- |
| `CODING.md` | Coding rules for every language; read before writing code. |
| `AGENTS.md` in a directory | Scope, map, checks, and gotchas for that subtree; a sibling `CLAUDE.md` symlinks to it. |
| `.agents/skills/` | Task workflows, and `<topic>-pattern` skills that say how a shared pattern is done here. Cursor loads this directory. `.claude/skills` and `.pi/skills` symlink here. |
| `.agents/rules/` | Path-scoped conventions, loaded when you touch matching files. `.claude/rules` and `.cursor/rules` symlink here. |
| `.agents/agents/` | Subagents (`auditor`, `browser-verifier`, `db-reviewer`, `prior-art`). `.claude/agents` symlinks here. |
| `.agents/templates/` | Templates for new rules and `AGENTS.md` files. |
| `rules/ast-grep/` | Mechanically enforced code rules, run by `just check`. |

Real files live in `.agents/`; tool-specific directories only symlink to it.

## Read when relevant

| Task | Guide |
| --- | --- |
| Any repeated code shape (the full list of pattern skills) | `pattern-pattern` skill |
| Rust crate layout: domain, inbound, outbound, ports | `hex-pattern` skill |
| Postgres tables, queries, repos, migrations, the `.sqlx` cache | `sqlx-pattern` skill, [Database development](docs/development/database.md) |
| SQS queues, Kafka events, workers, DLQs | `queues-pattern` skill |
| Authentication, entity access, receipts, grants | `permissions-pattern` skill |
| Config values, secrets, service URLs, queue names; URL types | `config-pattern`, `typed-urls-pattern` skills |
| HTTP endpoints and clients; GraphQL fields; service-to-service calls | `http-pattern`, `graphql-pattern`, `rpc-pattern` skills |
| Live updates, websockets, subscriptions | `realtime-pattern` skill |
| Redis: rate limits, caches, streams | `redis-pattern` skill |
| Workers, schedules, leases, outboxes; Lambdas; Cloudflare Workers | `background-jobs-pattern`, `lambda-pattern`, `cloudflare-worker-pattern` skills |
| AI tools and attachments; paid provider calls and usage metering | `ai-tool-pattern`, `attachment-pattern`, `metered-gateway-pattern` skills |
| A new entity kind; notifications; inbound webhooks | `entity-pattern`, `notifications-pattern`, `webhooks-pattern` skills |
| Third-party APIs, user OAuth connections, importers | `external-provider-pattern`, `connected-accounts-pattern`, `importer-pattern` skills |
| Writing or fixing tests | `testing-pattern` skill |
| Web queries, mutations, GraphQL documents, the normalized cache | `web-data-pattern` skill |
| Reusing database storage or separating it from an app entity | `database-pattern` skill |
| Adding collaborative markdown to a feature | `collab-surface-pattern` skill |
| Editing frontend or backend code that adds a flow, view, or hot path, or tracing one | `observability-pattern` skill |
| Finding slow web or desktop app flows in Datadog | `perf-investigation` skill |
| Finding why agent sessions are slow, costly, or wrong | `agent-session-analysis` skill |
| Adding, reading or removing a feature flag (web or backend) | `feature-flags-pattern` skill |
| Rust code, builds, or tests | [Rust development](docs/development/rust.md) |
| Reviewing a diff before a push: query cost, migration locks | `review` skill |
| Web frontend | [Web agent guide](apps/web/AGENTS.md) |
| Writing TypeScript unit tests (`.test.ts` / `.test.tsx`) | `writing-typescript-unit-tests` skill, [web testing rule](.agents/rules/web/testing.md) |
| iOS App Store releases, breaking Tauri changes, native build floors | [iOS releases](apps/web/docs/ios-releases.md) |
| Android Play releases from pull requests | [Android development](docs/development/android.md) |
| Running CI on a pull request | [CI on pull requests](docs/development/ci.md), `run-ci` skill |
| Email body rendering or snapshots | [Standalone renderer](packages/email-renderer/README.md) |
| Running the frontend or backend on a local machine | [Running locally](docs/development/running-locally.md) |
| Giving the user a local preview link | `local-preview` skill |
| Working inside Cursor Cloud | [Cursor Cloud](docs/development/cursor-cloud.md) |
| Driving the app through a browser | [App agent guide](docs/agent-guide/README.md) |
| Agent MCP servers, including GoAlert | [MCP servers](docs/development/mcp-servers.md) |
| Adding or changing SDK methods | [SDK rule](.agents/rules/sdk.md), `add-sdk-endpoint` skill |
| SDK version bumps and npm publishing | [SDK release guide](packages/sdk/RELEASING.md), [release-sdk skill](.agents/skills/release-sdk/SKILL.md) |
| Adding a service, worker, or Pulumi stack | [New service guide](docs/guides/new-service.md) |
| Infrastructure, Pulumi, or deploys | [Infrastructure guide](docs/development/infrastructure.md) |

## Rules

**Working with the user**

- Do only what was asked. Questions get answers, not code changes.
- Commit as you go, in small logical commits on a feature branch, without
  asking. Never commit to `main`. Push or open a PR only when asked.
  Once authorized, finish in-scope review fixes and follow-up pushes without
  per-fix confirmation.
- Keep each feature's development, validation, and local preview on one branch/worktree.
- Flag real risks; once the user decides, act on it.
- When the user gives improvement advice that applies beyond the current task, update the agent guidance it belongs in, in the same change (see **Keeping guidance current**).
- Disagree when they're wrong. No flattery.
- Answer simple questions directly.
- For UI work, ask how it should behave on mobile unless that's obvious.
- Ground UI proposals and prototypes in the existing Macro app screens and
  design system, preserving its shell, typography, controls, and spacing.
- Treat an approved UI proposal followed by a PR request as a request to
  implement it; keep standalone prototypes outside the repository unless asked.
- Be brief. No justification essays, no time estimates.
- Before fixing a bug, run the `prior-art` subagent and cite what it found in the postmortem.
- Every bug fix PR (`fix(...)` title) adds a `postmortems/` file in the same PR (`postmortem` skill).

**Environment**

- Never touch production (data, services, consoles, secrets) without explicit
  permission.
- Never deploy (`pulumi up`, `wrangler deploy`, workflow dispatch) without
  explicit permission for that deploy.
- Never reset databases or wipe stack volumes without approval.
- Do not create private Cargo target directories or other task-specific large caches under `~/.cache`; use normal repository targets with shared kache/sccache, and remove large temporary artifacts you create before handoff.
- Never paste or commit secrets, or put customer PII (emails, phones,
  addresses) in commits, PR titles, or PR descriptions.
- PR titles and bodies, commits, review replies, comments, and docs describe
  only the code. Never name people, customers, their companies or products,
  places, or support channels and tickets; state any reason in general terms.
  See the `git` skill's Privacy section; CI's `PR Privacy Check` enforces it.
- Never `git stash`; it's shared across sessions.
- Memory is context, not authority; verify against code.
- Treat hosted dev data as real. `.cursor/*.sh` is Cursor Cloud only.
- Use the repository's normal Cargo target and shared kache/sccache caches; never create private Cargo targets or large caches under `~/.cache`, and remove large temporary artifacts you create.
- Use `\cd` instead of `cd`.

## Before handing off

- Commits, branches, and PRs follow the `git` skill: Conventional Commit titles
  such as `fix(onboarding): preserve team inputs`, and Why / What bodies with no test plan.
- Run the `review` skill before every push to a PR, and fix or justify its
  findings; changed service SQL or migrations always get its database
  reviews, and changed on-device cache queries its cache query review.
- Run the `audit` skill (via the `auditor` subagent) before saying work is done.
- Update every doc your change makes stale, in the same change: the `AGENTS.md`
  of each directory you touched, `docs/guides/`, `docs/architecture/`, the
  agent guide, READMEs, rules, and skills. Search for the names you changed.
- A new crate, service, or package gets an `AGENTS.md` from the
  [template](.agents/templates/AGENTS.md); one you change keeps its `AGENTS.md`
  current. Add the sibling symlink (`ln -s AGENTS.md CLAUDE.md`) so Claude Code
  reads it too.
- Open pull requests ready for review. If one is created as a draft, mark it
  ready for review before handing off.
- Run CI deliberately with the `run-ci` label (`run-ci` skill): at a
  checkpoint, a coherent locally tested chunk you want real CI on before
  building further, or when you think the PR is done. Never after every push,
  and never instead of local checks. A PR is done only when `CI gate` passes on
  its latest commit.
- Test the affected packages/services individually before committing. Use the
  relevant guide for setup; there is no root `just test` recipe. PR CI runs
  none of the web app, workspace Rust, functional or browser suites; they run
  on `main` after the merge ([Main tests](docs/development/ci.md#main-tests)).
- For code changes, run `just check` (format/lint/code rules scoped to changes).
  `just check full` adds TypeScript checking and Rust clippy; `just rust-check` is
  the workspace Rust type check. These checks do not replace tests.
- Leave browser checks, browser fixtures, and screenshots to the user when requested; keep the requested preview running and stop browsers or local stacks you started solely for verification.
- If routes, creation flows, editors, AI surfaces, or composer behavior change,
  update the corresponding [app agent guide](docs/agent-guide/README.md) in the same change.
- Report what you tested and any checks blocked by the environment.

## Keeping guidance current

Update the docs in the same change whenever:

- the user gives feedback that applies beyond the current task,
- you and the user settle on a new convention or reverse an old one,
- you find a doc, rule, or guide that is wrong or stale.

Put it in exactly one place, the narrowest that fits:

| Kind of guidance | Goes in |
| --- | --- |
| How to behave with the user, or a cross-cutting guardrail | This file, **Rules** |
| A coding rule for every language | `CODING.md` |
| A convention for certain paths (Rust, web, DB, infra) | `.agents/rules/<area>/`, from the [rule template](.agents/templates/rule.md) |
| Something checkable by a tool | An ast-grep rule in `rules/ast-grep/`, a script in `checks/`, or a lint, instead of prose |
| Navigation, recipes, or gotchas for one directory | That directory's `AGENTS.md`, from the [template](.agents/templates/AGENTS.md) |
| How a repeated code shape is done here, and the crate to copy | A `<topic>-pattern` skill in `.agents/skills/` (see `pattern-pattern`) |
| A repeatable multi-step task | A skill in `.agents/skills/` |
| An end-to-end walkthrough of a change | `docs/guides/` |
| How a system works | `docs/architecture/` |

How:

- Edit the existing entry before adding a new one; delete what the change makes
  wrong. Never leave two versions of the same rule.
- Write the rule as one imperative line, with the reason only when it isn't
  obvious. ID-bearing rules take the next free number.
- Keep this file short: rules and links, no journals, command lists, or runbooks.
- Tell the user which doc you changed and how, in one line.
