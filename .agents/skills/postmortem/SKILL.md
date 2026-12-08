---
name: postmortem
description: Find prior art before fixing a bug, and write the postmortem every fix PR carries. Use when starting a bug fix, when a PR title starts with `fix`, or when asked to write or backfill a postmortem.
---

# Postmortem

Every pull request titled `fix(...)` adds one file under `postmortems/` in the
same PR. The format is in [postmortems/README.md](../../../postmortems/README.md).

## 1. Before fixing: prior art

Run the `prior-art` subagent with the bug's symptom, the error text, and the
files, crates, or scope you suspect. Read what it returns before choosing a fix:
an earlier fix of the same root cause may have been incomplete, or reverted for
a reason that still holds. Without the subagent, follow
`.agents/agents/prior-art.md` yourself.

## 2. Write it

Copy [postmortems/TEMPLATE.md](../../../postmortems/TEMPLATE.md) to
`postmortems/<YYYY>/<YYYY-MM-DD>-pr<N>-<slug>.md`. Before the PR exists, use
today's date and fix the number and name once it is opened.

- Frontmatter: `area` is the PR title's scope, `paths` the files changed
  (`git diff --name-only origin/main`), `source: written`. Replace every
  placeholder, including the `#0` link. Keep today's `date` at merge; no merge
  date goes in the file.
- Root cause: the actual cause, not the symptom restated.
- Prevention: the test or check that now fails on this bug. If none, say why.
- Prior art: the subagent's lines, or `None found.`
- A few lines per section. No people, customers, or support links (git skill,
  Privacy).
- `just checks` validates the name and frontmatter (`postmortem_files.py`) and,
  with `PR_TITLE`, `PR_NUMBER` and `PR_BASE` set, that a fix PR adds its file.

## 3. Backfill

`python3 tooling/scripts/postmortems/backfill.py` adds files for fix PRs merged
since the last run. It caches API responses in `~/tmp/postmortems-cache`, skips
existing files, and never rewrites `source: written`. Commit its output on its
own.
