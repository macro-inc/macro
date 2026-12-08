# Postmortems

One short file per bug fix, so the next agent fixing a bug in the same area can
find what went wrong before and what was learned.

## When

Every pull request titled `fix(...)` adds its postmortem in the same PR; CI's
repository checks fail a fix PR without one (`checks/checks/python/postmortem_for_fix.py`).
The check reads the title when `PR CI` runs, so after retitling a PR to `fix(...)`,
request CI again (`run-ci`). Before
fixing, run the `prior-art` subagent and cite what it found under **Prior art**.
The `postmortem` skill walks through both.

## Format

`postmortems/<YYYY>/<YYYY-MM-DD>-pr<N>-<slug>.md`, from [TEMPLATE.md](TEMPLATE.md).
Write it before merge with the PR number and today's date, and leave the date as
written: the author cannot know the merge date, and the PR link shows it. The
slug is the PR summary in kebab case.

`checks/checks/python/postmortem_files.py` validates every file here: the name,
the date, and the frontmatter below, with no template placeholder left. It runs
in `just checks` and in every `PR CI` run.

Frontmatter (a `paths_total` count may follow when `paths` was cut at 100):

| Key | Value |
| --- | --- |
| `pr` | PR number. |
| `title` | The PR title. |
| `date` | The day it was written, `YYYY-MM-DD`; backfilled files use the merge date. |
| `area` | The Conventional Commit scope (`channels`, `sync-service`); `repo` when unscoped. |
| `crates` | Crates, services, apps, and packages touched, by directory name. |
| `paths` | Files changed (at most 100). |
| `severity` | `user-facing`, `internal` (tooling, docs, tests, infra), or `ci`. |
| `source` | `written` by the fixer, `backfilled` from GitHub, or `enriched`: backfilled, then rewritten from the PR's diff. |

Sections, in order: Symptom, Root cause, Fix, How it was found, Prevention,
Prior art. Keep each to a few lines. Write `_not recorded_` rather than
guessing. The git skill's Privacy section applies: no people, customers, or
support links.

## Backfill

Files with `source: backfilled` were generated from merged `fix` PRs by
[`tooling/scripts/postmortems/backfill.py`](../tooling/scripts/postmortems/backfill.py),
from PR metadata only: a body's Why or Root cause became **Root cause**, its
What or Summary became **Fix**, and a body with no headings became **Fix**.
Prevention lists the test files the PR changed when the body said nothing.
Severity is a heuristic from the changed paths. Emails, tokens, and @mentions
were scrubbed, and a section the PII or privacy patterns still matched was
dropped. Rerun the script to add newly merged PRs; it skips existing files and
rewrites only `backfilled` ones with `--refresh`.

Files with `source: enriched` were then rewritten section by section by agents
reading each PR's merge diff and description; a section the evidence did not
support stays `_not recorded_`. When you improve a backfilled or enriched file
by hand, set `source: written`.

## Searching

```sh
rg -l '^area: "channels"' postmortems/
rg -l 'crates/agent_session' postmortems/
rg -i 'replica lag' postmortems/
```
