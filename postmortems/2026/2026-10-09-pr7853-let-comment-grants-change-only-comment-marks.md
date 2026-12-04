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
source: backfilled
---

# fix(sync-service): let comment grants change only comment marks

[#7853](https://github.com/macro-inc/macro/pull/7853), merged 2026-10-09.

## Symptom

A comment-level document JWT could write any CRDT update. `AccessLevel::can_edit_for(SessionKind::Document)` set the minimum to `Comment`, so anyone with comment access could rewrite a document's body over the sync websocket.

Commenters do have to write the CRDT, because a comment anchor is a `comment-mark` node in the Lexical tree (`CREATE_DRAFT_COMMENT_COMMAND` wraps the selection). So the server can't simply stop commenter writes; it has to check what each one changes.

## Root cause

_not recorded_

## Fix

- **sync-service.** Grants now map to `WriteAccess::{None, CommentMarks, Full}`. For `CommentMarks`, `DocumentState::root_change` imports the updates into a fork of the document. An update is refused when it:
  - writes outside the Lexical `root`;
  - depends on history the server lacks, which would otherwise leave it pending in the document forever.

  Otherwise the before and after roots go to lexical-service. Any failure is refused, with no fallback. Editors skip the check, so their latency is unchanged. Messages are already serialized by `mutation_barrier`, so the check sees exactly the state the import will use.
- **lexical-service.** `POST /comment-only-change` takes `{before, after}` editor states. It drops node identity state (`id`, `peerId`, `sharedPeerIds`, `local`), unwraps comment marks, and lets Lexical re-merge the text nodes a mark split. Then it compares the two states. Other node state, such as `pinnedPropertyIds`, still has to match.
- **web.** `MarkdownEditor` had two `setEditable` effects. When only `canComment` changed, the commenter one won and made a commenter's editor editable. It's removed.

A refused update gets no ack, which is the same as a View session today. An explicit "rejected, resync" message, so a misbehaving client drops its local changes, is a follow-up.

## How it was found

_not recorded_

## Prevention

- lexical-service: `bun test src/lib/` (19 pass) and `bun run check`.
  - New cases: wrap, unwrap and mark-metadata changes are accepted; a mark next to text already stored in pieces is accepted; a mark made by Lexical's own `$wrapSelectionInMarkNode` is accepted; text, format, block-order, block-removal and non-identity state changes are rejected; unparseable input throws.
- Real client path, run once and not committed: comment marks placed and removed by ai-editing-worker's `applyCommentMarkChange` all pass the check. That covers the real Lexical/Loro binding, across bold text, a list item and a quote. Changing "lazy dog" in the same document fails it.
- sync-service: `cargo test -p sync_service` (46 pass, including `root_change` and `write_access_for` tests) and the full vitest e2e suite (114 pass, 14 skipped).
  - New `tests/comment_marks.test.ts` runs against a stand-in lexical-service and covers accept, refuse, check failure, writes outside root (no check made) and editors (no check made). It fails against the old behaviour.
  - `surface_isolation`'s commenter case now asserts that the document write is refused.
- `just check`, `cargo clippy -p sync_service --tests`, the wasm32 build, and the web typecheck.
- Not done: driving a commenter in a real browser against a local stack.

## Prior art

_not recorded_
