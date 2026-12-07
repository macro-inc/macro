---
pr: 2020
title: "fix(ci): fix claude review bot"
date: 2026-03-18
area: "ci"
crates: []
paths:
  - ".github/workflows/claude-code-review.yml"
  - ".github/workflows/claude.yml"
severity: ci
source: enriched
---

# fix(ci): fix claude review bot

[#2020](https://github.com/macro-inc/macro/pull/2020), merged 2026-03-18.

## Symptom

The automated review workflow lacked permission to write to pull requests.

## Root cause

`.github/workflows/claude-code-review.yml` and `.github/workflows/claude.yml` granted read-only pull request access.

## Fix

Both workflows grant `pull-requests: write`. This gives the review jobs the permission needed to write pull request updates.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
