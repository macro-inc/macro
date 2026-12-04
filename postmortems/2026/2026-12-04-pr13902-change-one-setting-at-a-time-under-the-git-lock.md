---
pr: 13902
title: "fix(teammate): change one setting at a time under the git lock"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/git/git.ts"
  - "packages/teammate/behavior/capabilities/settings/index.ts"
  - "packages/teammate/behavior/capabilities/settings/test/settings.test.ts"
  - "postmortems/2026/2026-12-04-pr13902-change-one-setting-at-a-time-under-the-git-lock.md"
severity: user-facing
source: written
---

# fix(teammate): change one setting at a time under the git lock

[#13902](https://github.com/macro-inc/macro/pull/13902), merged 2026-12-04.

## Symptom

Two `setMySetting` calls at once (two tool calls in one turn, or two processes) could each report their change confirmed while the second write undid the first.

## Root cause

`changeBehavior` read `config/behavior.json`, spread the change over it and wrote the whole file, and only took the git lock inside `commit`, after the write and read-back. Both changes could read the same file before either wrote.

## Fix

The read, write, read-back and commit run under the git lock (`commitHeld` commits with the lock already held). A lock that stays busy refuses the change before anything is written, so a setting change no longer returns a `locked` commit.

## How it was found

Code reading (a TypeScript slop audit of the teammate runtime).

## Prevention

`settings/test/settings.test.ts`: two changes started together both hold; a busy lock writes nothing.

## Prior art

None found for this race. #12979 (`migrations/decide.ts`) already holds the repository lock from start to push with a `locked()` helper, the pattern followed here; #13677 made a setting change commit itself, which is where the commit-after-write order came from.
