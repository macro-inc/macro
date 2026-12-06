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

Then run the [`review`](../review/SKILL.md) skill: it runs the checks that
apply to the diff and the risk reviews (database, cache queries). Fix every
`fail` and `block` before pushing; fix or justify the rest in the PR body.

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
ready. A PR whose `CI gate` is failing, still running, or not run on its latest
commit is not done: run CI (below), wait, and fix failures before handing off.

## CI

CI runs only when asked: adding the `run-ci` label runs every check on the PR's
head commit (`PR CI`) and the label comes off as the run starts. The result is
the `CI gate` status on that commit, which `main` requires on the PR's latest
commit, so every push needs a new run. More in
[CI on pull requests](../../../docs/development/ci.md).

**When.** After the local checks pass: at a checkpoint (a coherent, locally
tested chunk), when you think the PR is done, and after pushing a CI fix. Not
after every push, and never instead of local checks.

**Run it.** Push, wait until `gh pr view <pr> --json headRefOid` shows your
commit (a label that beats the push fails at once), then:

```sh
gh api -X DELETE repos/macro-inc/macro/issues/<pr>/labels/run-ci   # if still on
gh api repos/macro-inc/macro/issues/<pr>/labels -f "labels[]=run-ci"
```

A new PR can take `--label run-ci` on `gh pr create`. A new run cancels the
PR's previous one. A request on a head that already passed runs nothing
(`Passed on <sha>; add run-ci again to rerun`); add the label again to force a
run (merge train `train/` branches and re-runs always run). Draft PRs run
too, and other labels never start or cancel CI. In a native stack, keep each member on its parent and label each one;
GitHub refuses to retarget them, so if the gate is never requested, report
that rather than unstacking. A non-native stacked PR whose label starts
nothing can target `main` for the run
(`gh api -X PATCH repos/macro-inc/macro/pulls/<pr> -f base=main`): wait for
`MERGEABLE`, re-add the label, set the base back once `CI gate` reports, and
don't merge it while its base is `main`. The test suites aren't in `PR CI`
(they run on `main` after the merge), so run the affected tests locally first.
The email end-to-end suites are not in
`PR CI`; for email or calendar changes run `email_e2e_browser.yml` and
`email_e2e.yml` with `gh workflow run <file> --ref <branch>`.

**Wait.** Once `CI gate` says `Running on <sha>`, wait with
`gh pr checks <pr> --watch --required --fail-fast` (not before: a
`Not run on this commit` gate stays pending forever), never your own polling
loop. To read the state once, use the `CI gate` row of `gh pr checks <pr>`.

| `CI gate` | Do |
| --- | --- |
| pending, `Not run on this commit` | Add the label |
| pending, `Running on <sha>` | Wait |
| pass, `Passed on <sha>` | Done |
| pass, `Passed on <sha>; add run-ci again to rerun` | Nothing ran on a passed head: done, or add the label again to force a run |
| fail, `Failed: <jobs>` | Read `gh run view <run-id> --log-failed`, fix, push, run again |
| fail, `The PR moved on ...` / `The merge commit did not include ...` | Labelled too soon after a push: add the label again |
| fail, `PR CI can't start` or missing | The PR conflicts with `main` (or predates `PR CI`): merge `main` in, push, add the label |

GitHub builds `PR CI` from the PR's merge commit with `main`, rebuilt on a push
but not when `main` moves, and runs nothing on a conflicting PR: re-adding the
label without merging `main` in does nothing.

**Failures.** Fix every failure the branch caused and run again. For an
unrelated one (a flaky job), note the job and error in the PR body, rerun only
the failed jobs once (`gh run rerun <run-id> --failed`; `CI gate` updates when
they finish), and report it as a blocker if it fails again.

**Fork PRs.** A maintainer adds the label after reading the diff, since the run
executes the fork's code; re-running a fork's failed jobs doesn't update
`CI gate`, so add the label again. A fork that changes `.github/` or
`xtask_workflows` fails with `fork changes CI workflows`: push it to a branch
here and run CI on a PR from that branch.

## Fix PRs

A PR titled `fix(...)` adds its postmortem under `postmortems/` in the same
PR; see the [`postmortem`](../postmortem/SKILL.md) skill.

## Updating a PR

Push follow-up commits rather than force-pushing over review history, unless the
user asks for a rebase. When the scope changes, update the title and the What
section to match.
