# docx_unzip_handler

Documents Lambda: unzips uploaded `.docx` files from S3 and converts their XML
parts into a Bill Of Materials (BOM) in MacroDB. The upload-finalize step that
triggers it is `document_upload_finalizer_handler`. `README.md` has local setup
and the manual invoke payload.

## Checks

- `just rust-test -p docx_unzip_handler` needs local MacroDB (`just run_dbs`,
  `just initialize_dbs`, and the README's `uuid-ossp` extension).
- After schema or query changes, `nix develop --command just prepare_db` from
  the repository root before `make build`.

## Gotchas

- `read_upload` (`src/service/document/read_upload.rs`) says what the bytes
  are and `route` what to do with them:
  - an upload without Word parts is kept at
    `{owner}/{document_id}/original.docx`, where Download serves it;
  - an unreadable one (encrypted or damaged) is marked `failed` with the reason
    through `PgDocumentRepo` and not converted;
  - a legacy Word file (`.doc`) gets the upgrade's output written beside it at
    `{bom}.upgraded[.{trace_id}].docx`, whose object-created event runs this
    Lambda again;
  - the rest convert to PDF.
- Upgrade output (its key parsed in `src/models.rs`) is unzipped only when it
  is a Word document and fails as `damaged` otherwise, so it never asks for
  another upgrade.
- The `docx_unzip.process_upload` span records `upload`, `route`, `failure`,
  `upgrade_job_id` (the convert service's `job_id`) and, on the second pass,
  `upstream_trace_id`: S3 events carry no trace context.
- Don't build this crate for deployment from this directory; use the
  repository's Lambda build path (`make build` here targets the Lambda release
  artifact).
