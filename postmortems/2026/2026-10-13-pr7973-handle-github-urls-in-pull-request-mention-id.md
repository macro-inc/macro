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
source: enriched
---

# fix: handle GitHub URLs in pull request mention id field

[#7973](https://github.com/macro-inc/macro/pull/7973), merged 2026-10-13.

## Symptom

Pull request mentions could fail to resolve when an agent placed the GitHub URL in the ID field.

## Root cause

`PullRequestMentionNode` treated the field as an entity ID, and `github_ref()` in `mention_utils` only read the separate URL field.

## Fix

The Lexical node recognizes a GitHub pull request URL in the ID slot, and the Rust parser uses it as a fallback. The storage client URL-encodes the foreign entity path segment.

## How it was found

_not recorded_

## Prevention

`crates/mention_utils/src/tests.rs` and `packages/lexical-core/tests/pr-mention.test.ts` cover pull request URLs provided as IDs.

## Prior art

None found.
