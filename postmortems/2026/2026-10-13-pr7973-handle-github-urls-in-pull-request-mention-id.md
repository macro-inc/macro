---
pr: 7973
title: "fix: handle GitHub URLs in pull request mention id field"
date: 2026-10-13
area: "repo"
crates:
  - "lexical-core"
  - "mention_utils"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "crates/mention_utils/src/parse.rs"
  - "crates/mention_utils/src/tests.rs"
  - "packages/lexical-core/nodes/PullRequestMentionNode.ts"
  - "packages/lexical-core/tests/pr-mention.test.ts"
severity: user-facing
source: backfilled
---

# fix: handle GitHub URLs in pull request mention id field

[#7973](https://github.com/macro-inc/macro/pull/7973), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Agents sometimes write GitHub pull request URLs directly in the `id` field of pull request mentions instead of the `url` field. This change adds support for reading the GitHub URL from `id` when `url` is empty or missing, ensuring mentions are correctly parsed regardless of which field contains the URL.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/mention_utils/src/tests.rs`
- `packages/lexical-core/tests/pr-mention.test.ts`

## Prior art

_not recorded_
