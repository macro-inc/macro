---
pr: 7853
title: "fix(sync-service): let comment grants change only comment marks"
date: 2026-10-09
area: "sync-service"
crates:
  - "lexical-service"
  - "sync-service"
  - "web"
paths:
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "docker/sync-service.Dockerfile"
  - "services/lexical-service/src/endpoints/comment-only-change.ts"
  - "services/lexical-service/src/index.ts"
  - "services/lexical-service/src/lib/comment-only-change.test.ts"
  - "services/lexical-service/src/lib/comment-only-change.ts"
  - "services/sync-service/src/auth.rs"
  - "services/sync-service/src/auth/test.rs"
  - "services/sync-service/src/durable_object.rs"
  - "services/sync-service/src/durable_object/surface_api.rs"
  - "services/sync-service/src/lexical_service.rs"
  - "services/sync-service/src/lib.rs"
  - "services/sync-service/src/socket/protocol.rs"
  - "services/sync-service/src/state.rs"
  - "services/sync-service/src/state/test.rs"
  - "services/sync-service/tests/comment_marks.test.ts"
  - "services/sync-service/tests/surface_isolation.test.ts"
  - "services/sync-service/tests/utils.ts"
  - "services/sync-service/wrangler.docker.toml"
  - "services/sync-service/wrangler.toml"
severity: user-facing
source: enriched
---

# fix(sync-service): let comment grants change only comment marks

[#7853](https://github.com/macro-inc/macro/pull/7853), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

The sync service treated comment-level document grants as general CRDT write access, although comment anchors require only limited editor changes.

## Fix

The sync service distinguishes comment-mark writes from full writes and validates the effect of a comment-only update before applying it. The lexical service supplies the comment-only comparison and the editor uses the restricted path.

## How it was found

_not recorded_

## Prevention

`services/lexical-service/src/lib/comment-only-change.test.ts` checks comment-only editor changes. `services/sync-service/tests/comment_marks.test.ts` and `surface_isolation.test.ts` cover write restrictions.

## Prior art

None found.
