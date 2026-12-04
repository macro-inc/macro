# docx_unzip_handler

## What it is

Documents feature: Lambda that unzips uploaded `.docx` files from S3 and
converts their XML parts into a Bill Of Materials (BOM) stored in MacroDB.

## Start here

- `src/handler.rs`: S3 event entry point — loops over records, resolves bucket/key.
- `src/service/document.rs`: pipeline — `read_upload` (classify by first bytes,
  then `unzip`) → `process` (BOM parts) → `upload_bom_parts`, with
  `handle_docx_unzip_failure` for error notification.
- `src/service/document/process_document.rs`: an upload without Word parts is
  kept at `{owner}/{document_id}/original.docx` in document storage, where
  Download serves it. One `read_upload` calls unreadable (encrypted or
  damaged) is marked `failed` with the reason through the documents crate's
  `PgDocumentRepo` and not converted. A legacy Word file (`.doc`) gets the
  `.doc` upgrade's conversion written beside the upload at
  `{bom}.upgraded[.{trace_id}].docx`, whose object-created event runs this
  Lambda again; the rest convert to PDF as before.
- `src/service/document/read_upload.rs`: `read_upload` says what the bytes
  are, `route` what to do with them. The upgrade's output (its key, parsed in
  `src/models.rs`) is unzipped only when it is a Word document and fails as
  `damaged` otherwise, so it never asks for another upgrade. The
  `docx_unzip.process_upload` span records `upload`, `route`, `failure`,
  `upgrade_job_id` (the convert service's `job_id`) and, on the second pass,
  `upstream_trace_id`: the S3 event carries no trace context.
- `README.md`: local setup, `make build`, and the manual invoke payload.

## Scope

- Owns: unzipping `.docx` archives and extracting their parts into the BOM
  representation; keeping the original of uploads without parts, marking the
  unreadable ones failed and upgrading legacy Word files renamed `.docx`;
  notifying on unzip failure.
- Not here: the upload-finalize step that triggers this (file type detection,
  legacy format upgrade) → `document_upload_finalizer_handler`.

## Recipes

- Add a new BOM part type: `src/service/document/bom_parts.rs` (or sibling
  module under `src/service/document/`) → `src/service/document.rs` re-export.
- Change failure handling: `src/service/document/notify_docx_upload_job.rs`.

## Checks

- `cargo test -p docx_unzip_handler` (`SQLX_OFFLINE` unset; needs local MacroDB
  — `just run_dbs`, `just initialize_dbs`, plus `CREATE EXTENSION IF NOT EXISTS
  "uuid-ossp";` per the README's one-time setup).
- `nix develop --command just prepare_db` from the repo root after schema/query changes, before `make build`.

## Gotchas

- Do not build this crate for deployment from this directory — use the repo's
  Lambda build path (`make build` here targets the Lambda release artifact).
