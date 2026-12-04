---
name: git
description: Read this before any git or GitHub operation. Use whenever you commit, branch, rebase, push, or open or update a pull request — including writing a commit message or PR title/body. Never include customer PII or secrets in commits, messages, or PR descriptions.
---

# Git and pull requests

Commit as you go on a feature branch, one logical change per commit, without
asking. Never commit to `main`. Push or open a PR only when the user asks.

## PII and secrets

Never put customer or third-party PII, or secrets, in a commit, commit
message, PR title, or PR description. That includes emails, phone numbers,
physical addresses, API keys, and tokens. Refer to people as "the customer"
or a placeholder (`customer@example.com`).

The pre-commit hook scans staged added lines; during merges its PII scan checks
additions relative to every parent. Gitleaks excludes only staged files identical
to the same path in an incoming parent; modified files remain scanned. Do not
skip the hook (`--no-verify`).
Do not add lines to `tooling/pii/exceptions` unless a human asks you to.

Before opening or updating a PR, reread the title and body and strip any PII
that came from logs, traces, or production data. `python3 tooling/pii/scan.py
--text -` reads a title or body from stdin; `--changed` is what `just check` runs.

## Branches

`<user>/<topic>` in kebab-case, for example `wolf/agent-rules`. One concern per
branch. For dependent work, stack branches and open one PR per layer, each based on
the branch below it.
Keep non-native stacks current from bottom to tip with parent merges, preserving each parent base and stacked-on body. For native stacks, use `gh stack link`, verify linear history between branches before merging, and obtain approval before a cascading rebase or force-push; `gh stack rebase`, `sync`, and `push` rewrite history.

For stacked PRs, merge main into the lowest branch first, then merge each updated parent upward before pushing its child.

Use the user's established branch prefix, not the OS username.

Before pushing a stack, verify each branch with `git merge-tree --write-tree origin/main <branch>`, not only against its parent; regenerate conflicted SDK clients from merged specifications.

## Commits and PR titles

[Conventional Commits](https://www.conventionalcommits.org): `type(scope): summary`.
The PR title follows the same form; squash merges use it as the commit on `main`.

- **type:** `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `ci`, `build`,
  `chore`. A breaking change adds `!` (`feat!:`) and says what breaks in the body.
- **scope:** the feature or crate a reader would recognise, lowercase:
  `channels`, `crm`, `auth`, `mcp`, `sync-service`. Omit it when the change is
  genuinely repo-wide.
- **summary:** what changes for the user or caller, imperative, lowercase start,
  no trailing period, about 72 characters at most.
  `fix(channels): open conversations without loading their read history`, not
  `fix: update channel loading logic`.
- **body:** why the change was needed and anything a reviewer can't see in the
  diff. Wrap at 72 columns.

## Privacy

Everything written into the repository or onto GitHub is public: PR titles and
bodies, commit messages, review comments and replies, code comments, docs, and
test fixtures. Describe the code change and nothing else.

- Never include personal data: names, emails, phone numbers, usernames,
  addresses, account or workspace ids of real users, or @mentions of people.
- Never name customers, prospects, partners, their companies, or their
  products. Name a third-party product only when the code integrates with it
  (`Slack integration`), never as the source of a request or report.
- Never cite support channels, tickets, chat channels or threads, calls,
  meetings, emails, or links into support tools or Macro, of any kind (tasks
  and agent sessions included: name a task by its reference, e.g. MACRO-7029,
  or in plain words). Don't say who asked or where it was reported.
- Never mention places tied to a person or customer (cities, offices, regions).
- When the reason matters, say it in general terms: "Users with long read
  histories saw channels load slowly", not "<customer> reported in
  <channel> that…". "A user request" is enough; omit the requester.
- Test fixtures and examples use placeholders (`user@example.com`, `Acme`),
  never data copied from a real account or conversation.
- Context the user gives you (a support thread, a customer name, a screenshot)
  stays in the conversation; restate it as the general problem before writing.

CI's `PR Privacy Check` fails a PR whose title, body, or commits contain
emails, phone numbers, @mentions, chat-channel names, or support-tool and Macro
workspace links (Dependabot PRs are exempt). It cannot see names, so passing it
is not enough: reread every title, body, and message against the list above.
Run it locally before pushing or opening a PR:

```sh
just pr-privacy                                   # commit messages on this branch
PR_TITLE="fix(x): ..." just pr-privacy body.md    # plus the PR title and body you will post
```

To fix a hit, edit the PR title or body, or reword the commit on your branch.

Run commit hooks in an isolated candidate checkout, or freeze all writers first, when sharing a worktree; prek parks and restores unstaged changes.

## Before pushing

Run what applies to the files you changed, and fix failures before pushing:

```sh
just check                                # format, lint, code rules on changed files
just pr-privacy                           # commit messages carry no personal details
cargo fmt --all -- --check                # any Rust change
cargo x deps --check                      # Cargo.toml or crate added/removed
cargo x workflows --check                 # workflow generators changed
cargo x kafka-topics --check              # macro_event_topics changed
```

GitHub Actions workflows are generated from Rust: edit
`tooling/xtask/crates/xtask_workflows`, never the YAML (see the
[workflows rule](../../rules/infra/github-workflows.md)).

Run the [`review`](../review/SKILL.md) skill on every PR pass, before the first
push and again after changes that add or alter what it covers. It picks the
reviews that apply to the diff; at least one always does, and a diff can
need several. A diff that touches SQL that runs in a service (its queries,
query builders or SQL functions) or a migration always gets the database
reviews (`query-review`, `migration-review`), and so does one that calls an
existing service query more often or over a wider scope. A diff that changes
a query against the on-device cache engine (cache-turso SQL or the code that
builds it, a web live query or keyed read, or a caller that widens one) gets
[`cache-query-review`](../cache-query-review/SKILL.md); widening a
cache-first read can also widen the service query for the rows the cache
lacks, which needs both. Fix every `block` finding before pushing; fix or
justify the rest in the PR body.

`query-review` checks the plan that the
[`query-writing`](../query-writing/SKILL.md) skill had you record for each
service query before committing it. A changed service query without one is
not ready to push.

Run the `audit` skill before handing off; it covers tests and area checks.

## PR description

Write for a reviewer who hasn't seen the conversation. Use these sections, in
order, and drop any that would be empty:

```markdown
## Why

The problem or goal, with the evidence: the bug and how it shows up, numbers
measured. Link GitHub issues; name Macro tasks by reference (MACRO-7029), never
by URL. Follow the Privacy section above.

## How it works

A short high-level explanation of the approach, plus an ASCII diagram of the
flow, data shape, or before/after when one helps (cross-service flows, state
machines, pipelines). Drop it for small or mechanical changes.

## What

- One bullet per meaningful change, in reading order. Name files or modules
  when it helps navigation. Call out decisions and alternatives rejected.

## Database review

Whenever a database review ran (changed SQL, migrations, or a caller that
widens a query): the `review` skill's table. One row per changed query or
migration statement, with the rows it touches at production size, the index
or lock it relies on, and the measured plan from `query-writing`. Justify any
finding left open.

## Cache query review

Whenever the change touches a query against the on-device cache: the
`cache-query-review` skill's table, each query at N and 2N.

## Follow-ups

- Work deliberately left out, with the reason.
```

No test plan or testing section in PR descriptions or commit messages: CI shows
the checks, and what you ran goes in your report to the user. Attach screenshots
or recordings to the PR for user-visible changes (see the `record-proof` skill
when available). Keep private addresses and tailnet-only links out of public PRs;
when captures stay local, describe the verification in words. Do not commit
verification captures unless explicitly requested.

## Handing off a PR

Open PRs ready for review, not as drafts; if one was created as a draft, mark it
ready. The `CI gate` passes only after a run requested with the `run-ci` label;
the [`run-ci` skill](../run-ci/SKILL.md) says when to request one. A PR whose
`CI gate` is failing, still running, or not run on the latest commit is not done:
wait on it and fix failures before handing off.

## Fix PRs

A PR titled `fix(...)` adds its postmortem under `postmortems/` in the same
PR; see the [`postmortem`](../postmortem/SKILL.md) skill.

## Updating a PR

Push follow-up commits rather than force-pushing over review history, unless the
user asks for a rebase. When the scope changes, update the title and the What
section to match.
