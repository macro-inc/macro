---
pr: 6789
title: "fix(messages): delete the discussion when its root is deleted"
date: 2026-09-22
area: "messages"
crates:
  - "messages"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/create-delete-message-confirmation.tsx"
  - "apps/web/src/features/channel/Channel/tests/create-delete-message-confirmation.test.tsx"
  - "apps/web/src/lib/queries/messages/mutations.ts"
  - "apps/web/src/lib/queries/messages/reconcile.ts"
  - "apps/web/src/lib/queries/messages/sync.ts"
  - "apps/web/src/lib/queries/messages/tests/mutations.test.tsx"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/messages/src/domain/api.rs"
  - "crates/messages/src/domain/service.rs"
  - "crates/messages/src/domain/service/test.rs"
  - "crates/messages/src/inbound/axum_router.rs"
  - "crates/messages/src/outbound/pg_message_repo/test.rs"
  - "docs/AGENT_GUIDE/documents.md"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(messages): delete the discussion when its root is deleted

[#6789](https://github.com/macro-inc/macro/pull/6789), merged 2026-09-22.

## Symptom

Deleting the root of a document discussion left its replies live and the document highlight attached.

## Root cause

`MessageService::delete` in `crates/messages/src/domain/service.rs` tombstoned only the requested message, leaving discussion teardown to a separate thread route.

## Fix

Deleting a discussion root now invokes the common discussion deletion path and returns the root tombstone. The web mutation applies the committed thread state on success and updates the confirmation to describe deleting the comment and replies.

## How it was found

The PR body records a live discussion in development with a deleted root and remaining replies.

## Prevention

`crates/messages/src/domain/service/test.rs` covers author and moderator behavior and preserves channel root semantics. The PostgreSQL repository test covers tombstone readback, and the web message mutation and confirmation tests cover the discussion delete flow.

## Prior art

- [#6628](https://github.com/macro-inc/macro/pull/6628): Removed the separate discussion delete action and identified root deletion as a follow-up.
