# document_text_extractor

Lambda that extracts text and citations from uploaded documents (PDFs rendered with
pdfium) into MacroDB, feeding search and citations. Entry points: `src/handler.rs` and
`src/handler/extract_text_citations.rs`; local setup is in `README.md`. Unopenable PDFs
and deleted documents are skipped, not retried.

## Checks

- `just rust-test -p document_text_extractor` (needs a local MacroDB: `just run_dbs`,
  `just initialize_dbs`).

## Gotchas

- Build for deployment only with `just services/document_text_extractor_service/build`
  from the repository root, never `cargo build` here; the `local`/`local-extract` features
  are for local iteration.
- `pdfium-lib/` vendors the PDF renderer; the `macos` feature switches `cargo lambda watch`
  to a Mac-compatible pdfium build.
