# Repository guide for coding agents

Macro is a document and collaboration app (Rust backend, SolidJS/Tauri web
frontend). `AGENTS.md` symlinks to `CLAUDE.md`; edit `CLAUDE.md` only.

## Start here

1. Read [CODING.md](CODING.md), then the affected subtree's `AGENTS.md` (if it
   has one) and only the task-relevant guides below.
2. Explore the code and callers you will change before editing.
3. Rules in `.agents/rules/` load by path; prefer them over older code. Real
   files live in `.agents/` (tool dirs symlink).

## Repository map

| Path | Contents |
| --- | --- |
| `apps/web/` | Web & Tauri app ([web guide](apps/web/AGENTS.md)). Other apps/packages live under `apps/`, `packages/`. |
| `services/`, `crates/` | Deployable services/workers (`Cargo.toml` package names) and reusable backend libraries grouped by feature (`crates/<group>/<crate>`, [index](crates/AGENTS.md)); MacroDB migrations in `crates/macro_db/macro_db_client/migrations/`. |
| `packages/{muppet,teammate,starter-agent}/` | Hosted agent teammate runtime (`docs/design/agent-teammates.md`). |
| `infra/`, `tooling/` | Pulumi/local infra and dev scripts / imported `just` recipes. |
| `checks/`, `rules/ast-grep/` | Python repo checks and ast-grep code rules run by `just check` and CI. |
| `.agents/{rules,skills,agents,templates}/` | Path-scoped rules, task skills, subagents (`auditor`, `browser-verifier`, `db-reviewer`, `prior-art`), and doc templates. |
| `postmortems/`, `docs/` | Bug-fix postmortems ([format](postmortems/README.md)) and guides/architecture/runbooks ([index](docs/README.md)). |

Hexagonal families live at `crates/<group>[/<subgroup>]/<name>/{core,inbound,outbound,cli}`:
depend on the layer packages; guidance and shared assets stay at the family
root. `python3 checks/run.py` verifies placement and boundaries.

## Read when relevant

- **Backend & DB:** [Rust dev](docs/development/rust.md) · [Database dev](docs/development/database.md) · [New service](docs/guides/new-service.md) · [Rust CLI](docs/development/cli.md) · Skills: `database-core`, `collab-surface-core`, `review`, `instrumentation`
- **Frontend & Mobile:** [Web guide](apps/web/AGENTS.md) · [Web testing rule](.agents/rules/web/testing.md) · [iOS releases](apps/web/docs/ios-releases.md) · [Android dev](docs/development/android.md) · [Email renderer](packages/email-renderer/README.md) · Skills: `writing-typescript-unit-tests`, `perf-investigation`
- **Local, Cloud & Browser:** [Running locally](docs/development/running-locally.md) · [Cursor Cloud](docs/development/cursor-cloud.md) · [App agent guide](docs/agent-guide/README.md) · [MCP servers](docs/development/mcp-servers.md) · Skills: `local-preview`, `agent-session-analysis`
- **Feature flags:** add to `feature-flags.json` and PostHog; PostHog may have more (`feature-flags` skill)
- **CI, SDK & Infra:** [PR CI](docs/development/ci.md) (`run-ci` skill) · [SDK rule](.agents/rules/sdk.md) (`add-sdk-endpoint` skill) · [SDK release](packages/sdk/RELEASING.md) (`release-sdk` skill) · [Infrastructure](docs/development/infrastructure.md)

## Rules

**Working with the user**

- Do only what was asked; questions get answers, not edits. Be brief (no essays
  or time estimates). Disagree when wrong; no flattery.
- Commit small logical chunks on a feature branch without asking (never `main`);
  push or open a PR only when asked. Once authorized, finish in-scope review
  fixes and follow-up pushes without per-fix confirmation.
- Keep one feature's work, validation, and preview on one branch/worktree. Flag
  real risks; once the user decides, act on it.
- For UI work, ask about mobile behavior unless obvious; ground proposals in
  existing Macro screens and design system. Approved UI proposals followed by a
  PR request mean implement; keep standalone prototypes outside the repo.
- Before fixing a bug, run `prior-art` and cite it in the `postmortems/` file
  every `fix(...)` PR must add (`postmortem` skill).

**Environment & privacy**

- Never touch production, deploy (`pulumi up`, `wrangler deploy`, workflow
  dispatch), or reset databases / wipe stack volumes without explicit approval.
- Never create private Cargo target dirs or task-specific caches under
  `~/.cache`; use shared kache/sccache and remove large temporary artifacts.
- Never commit or paste secrets or customer PII. PR titles/bodies, commits,
  review replies, comments, and docs describe only code — never name people,
  customers, companies, products, places, or support channels/tickets (`git`
  skill Privacy section; enforced by `PR Privacy Check`).
- Never `git stash`; use `\cd` not `cd`; verify memory against code. Treat
  hosted dev data as real (`.cursor/*.sh` is Cursor Cloud only). Build/check/test
  only via `just` recipes (`just rust-test -p <pkg>`, [all](docs/development/rust.md#build-check-and-test)),
  never raw `cargo`/`bun`.

## Before handing off

- Follow the `git` skill (Conventional Commit titles, Why/What PR bodies, no
  test plan). Open PRs ready for review (not draft).
- Run `review` before every push (DB/cache reviews when touching SQL, migrations,
  or cache queries) and `audit` (via `auditor`) before saying work is done.
- Test affected packages/services locally (PR CI skips web, workspace Rust,
  functional, and browser suites; [`main` runs them](docs/development/ci.md#main-tests)). Run `just check` (`full`
  adds tsc/clippy).
- Add the `run-ci` label deliberately (`run-ci` skill) at checkpoints or when
  done — never after every push. A PR is done only when `CI gate` passes on its
  latest commit.
- Leave browser checks/screenshots to the user when requested; keep requested
  previews running and stop verification-only browsers/stacks. Report what you
  tested and any blocked checks.
- Update stale docs (touched `AGENTS.md`, `docs/`, [app agent guide](docs/agent-guide/README.md),
  READMEs, rules, skills) in the same change.

## Keeping guidance current

Update guidance in the narrowest single place when conventions change, docs go
stale, or the user gives reusable feedback (tell the user in one line):

- Cross-cutting behavior/guardrails → this file; universal code → `CODING.md`;
  path-scoped conventions → `.agents/rules/<area>/` ([template](.agents/templates/rule.md));
  mechanical checks → `rules/ast-grep/`, `checks/`, or a lint (prefer over prose);
  directory gotchas → that directory's `AGENTS.md` ([template](.agents/templates/AGENTS.md));
  workflows → `.agents/skills/`; walkthroughs/architecture → `docs/{guides,architecture}/`.
- Edit or delete existing rules instead of duplicating; write one imperative
  line with the next free ID when ID-bearing.
- Create a subdirectory `AGENTS.md` (with `ln -s AGENTS.md CLAUDE.md`) only when
  that directory has non-obvious invariants, boundaries, or gotchas — never
  boilerplate directory listings, PR logs, pixel specs, or runbooks.
  `agents_md_guardrails.py` (in `checks/`) enforces their links, symlinks
  and size budgets.
