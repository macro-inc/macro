---
pr: 13852
title: "fix(team_agents): delete, never recreate, the repository of a computer released mid-enrollment"
date: 2026-12-04
area: "team_agents"
crates:
  - "team_agents"
paths:
  - "crates/ai/teammates/team_agents/AGENTS.md"
  - "crates/ai/teammates/team_agents/core/src/service/enrollment.rs"
  - "crates/ai/teammates/team_agents/core/src/service/test.rs"
  - "postmortems/2026/2026-12-04-pr13852-delete-never-recreate-the-repository-of-a-computer-released.md"
severity: user-facing
source: written
---

# fix(team_agents): delete, never recreate, the repository of a computer released mid-enrollment

[#13852](https://github.com/macro-inc/macro/pull/13852), merged 2026-12-04.

## Symptom

A removed agent teammate's workspace repository could come back after the removal deleted it.

## Root cause

When the computer was released while its enrollment was issued, enrollment voided the repo token by calling `repos.create` again, which recreates a missing repository. The comment still said removal keeps the repository; removal now deletes it.

## Fix

The released branch calls `repos.delete` (a missing repository is success), as removal and the take-back of a failed invite do.

## How it was found

Code reading (an audit of the teammate backend).

## Prevention

`credentials_issued_as_a_removal_releases_the_computer_are_revoked` now expects `repo.delete`, not a second `repo.create`.

## Prior art

- #12928: closed the removal/enrollment race for an already released computer; this is the window during issuance it left.
