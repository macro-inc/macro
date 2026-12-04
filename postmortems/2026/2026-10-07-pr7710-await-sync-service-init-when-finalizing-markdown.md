---
pr: 7710
title: "fix(documents): await sync-service init when finalizing markdown uploads"
date: 2026-10-07
area: "documents"
crates:
  - "document_storage_service"
  - "documents"
paths:
  - "crates/documents/src/inbound/toolset.rs"
  - "crates/documents/src/outbound/markdown_init.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(documents): await sync-service init when finalizing markdown uploads

[#7710](https://github.com/macro-inc/macro/pull/7710), merged 2026-10-07.

## Symptom

Uploaded `.md` files can end up as documents that never load. A prod example is `01a114b8-7ea2-7971-a0bb-9e96e94c8498`, uploaded at 2026-10-07T04:56Z:

- `document-upload-finalizer-lambda-prod` logged `finalized document upload`.
- sync-service never received `/initialize`.
- The durable object holds only an empty `DOCUMENT_ID` key: no snapshot, no ops.
- Every open logs `ws.message.error`, and `/snapshot`, `/raw` and `/metadata` return 500.

`LexicalSyncMarkdownInitializer` always sent the snapshot to sync-service from a `tokio::spawn` task and returned straight away (`markdown_init.rs`). That's fine in DSS, which keeps running. In the upload finalizer Lambda, though, the handler returns and AWS freezes the sandbox while the task is still pending. If the POST hasn't gone out by then and that warm Lambda gets no further events, the write is lost silently, with no retry warning and no error log. `upload_finalize.rs` still marks the content location as `SyncService`, so the doc counts as ready but never loads.

## Root cause

_not recorded_

## Fix

The initializer now has two explicit modes:

- `LexicalSyncMarkdownInitializer::new` waits for the snapshot write, with the same 3 attempts and 1s delay, and returns any failure. The finalizer Lambda now errors, so EventBridge retries it, instead of marking the doc ready. A 409 (`snapshot already exists`) is not retried, and its message reaches the callers that already match on it (`upload_finalize.rs`, `markdown_backfill.rs`); until now their checks could never fire. The backfill CLI also uses this mode, since its process can exit with tasks still pending.
- `LexicalSyncMarkdownInitializer::detached` keeps the background task for the long-lived servers: DSS `server.rs` and the documents toolset. In-app creation stays optimistic (#3716, #3807).

## How it was found

_not recorded_

## Prevention

- `cargo test -p documents --all-features --lib`: 428 passed, including three new initializer tests:
  - awaited mode returns the sync failure after 3 attempts;
  - a 409 is attempted once and keeps its message;
  - detached mode returns the snapshot without waiting.
- `cargo test -p document_upload_finalizer_handler`: passed.
- `cargo check -p document_storage_service -p documents --all-features --bins`: passed, as did `just check`.
- I didn't run this end to end in a Lambda. The stuck prod doc still needs a one-off `/initialize`; its markdown is still in S3.

## Prior art

_not recorded_
