---
pr: 3837
title: "fix(task): github pr loading skeleton"
date: 2026-06-08
area: "task"
crates: []
paths:
  - "js/app/packages/block-md/component/InlineTaskGithubPullRequests.tsx"
severity: user-facing
source: enriched
---

# fix(task): github pr loading skeleton

[#3837](https://github.com/macro-inc/macro/pull/3837), merged 2026-06-08.

## Symptom

A task offered no loading indicator for its inline pull request data.

## Root cause

`InlineTaskGithubPullRequests.tsx` lacked a local loading fallback around the pull request query.

## Fix

Split the query-backed content from its parent and mount it only for tasks. Wrap it in Suspense with an inline pull request skeleton.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
