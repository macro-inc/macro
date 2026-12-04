---
pr: 5468
title: "fix(github): pr comment threading"
date: 2026-08-06
area: "github"
crates:
  - "documents"
  - "github"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/block-pr/component/GithubMessageView.tsx"
  - "apps/web/src/features/block-pr/component/PrTimeline.tsx"
  - "apps/web/src/features/block-pr/data/timeline.test.ts"
  - "apps/web/src/features/block-pr/data/timeline.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/githubPullRequestComment.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/githubPullRequestCommentInReplyToId.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/githubPullRequestCommentLine.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/githubPullRequestCommentOriginalLine.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/githubPullRequestCommentPath.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/githubPullRequestCommentPullRequestReviewId.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/githubPullRequestComment.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/githubPullRequestCommentInReplyToId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/githubPullRequestCommentLine.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/githubPullRequestCommentOriginalLine.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/githubPullRequestCommentPath.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/githubPullRequestCommentPullRequestReviewId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/documents/src/domain/models.rs"
  - "crates/github/src/domain/models/pull_request.rs"
  - "crates/github/src/domain/models/test.rs"
  - "crates/github/src/domain/service/sync/test.rs"
  - "crates/github/src/outbound/pull_request_metadata.rs"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(github): pr comment threading

[#5468](https://github.com/macro-inc/macro/pull/5468), merged 2026-08-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adds `in_reply_to` for pr comments so we can correctly thread them in the pr block view

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-pr/data/timeline.test.ts`

## Prior art

_not recorded_
