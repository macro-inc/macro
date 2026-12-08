---
pr: 14476
title: "fix(checks): stop asking postmortems for a merge date the author cannot know"
date: 2026-12-07
area: "checks"
crates:
  - "checks"
  - "postmortems"
paths:
  - ".agents/skills/postmortem/SKILL.md"
  - "checks/checks/python/postmortem_files.py"
  - "checks/tests/test_postmortem_files.py"
  - "postmortems/2026/2026-12-04-pr14021-leave-an-agents-page-with-nothing-behind-it.md"
  - "postmortems/2026/2026-12-07-pr14476-stop-asking-postmortems-for-a-merge-date-the-author-cannot-know.md"
  - "postmortems/README.md"
  - "postmortems/TEMPLATE.md"
severity: ci
source: written
---

# fix(checks): stop asking postmortems for a merge date the author cannot know

[#14476](https://github.com/macro-inc/macro/pull/14476).

## Symptom

`just check` failed on main: `postmortem_files.py` rejected the #14021
postmortem for its `merged YYYY-MM-DD` placeholder.

## Root cause

The template's link line asked for the merge date, but a fix PR's postmortem is
written and checked before the PR merges, so its author cannot know that date.
Once #13909 started rejecting the leftover placeholder, every new fix PR had to
invent a date or fail the check.

## Fix

The template's link line no longer carries a merge date, the check no longer
looks for that placeholder, and the #14021 file, the README and the postmortem
skill follow. Frontmatter `date` stays the day the file was written.

## How it was found

`just check` failing on main.

## Prevention

The template asks only for what the author knows when writing it; the title and
PR-link placeholders are still rejected.

## Prior art

- #13909 added the placeholder check and filled in 37 existing files' merge
  dates, without changing the template that asked for them.
- #12822 introduced the template with the merge-date line.
