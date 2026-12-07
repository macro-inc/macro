---
pr: 14593
title: "fix(teammate): write an empty list in frontmatter one way every time"
date: 2026-12-07
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/context/frontmatter.ts"
  - "packages/teammate/behavior/context/test/frontmatter.test.ts"
  - "packages/teammate/behavior/capabilities/jobs/test/fixtures/j1.md"
severity: internal
source: written
---

# fix(teammate): write an empty list in frontmatter one way every time

[#14593](https://github.com/macro-inc/macro/pull/14593).

## Symptom

Two tests in `jobs/test/file.test.ts` failed in some full teammate test runs
and passed when run alone. They wrote a job with no answers and compared
the result with a fixture byte for byte.

## Root cause

`Bun.YAML.stringify` writes an empty list on its key's line (`answers: []`)
in some runs, and on the line after it in others (`answers:` then `  []`).
Running other test files first changed which form it picked, so a bisect
over the files never pinned a single culprit. The fixture held one form.

## Fix

The frontmatter writer turns a key whose only value is an empty list on the
next line into `key: []`, so the text is the same whatever form Bun picks.
Reading never cared.

## How it was found

The full teammate suite failed these two tests on unrelated branches. They
passed alone and alongside each changed test file.

## Prevention

A frontmatter test pins the empty-list form, top-level and nested. A
byte-for-byte fixture of library output needs the writer to normalize every
form the library can produce.

## Prior art

None found for this writer. #12627 introduced job files.
