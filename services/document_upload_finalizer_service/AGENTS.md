# document_upload_finalizer_handler

Lambda that finalizes a document upload once the object lands in S3: resolves the file
type, upgrades legacy Office and `.xlsm` files (`documents::domain::legacy_office_upgrade`)
and initializes markdown content. Production runs through the EventBridge adapter, local
development through a LocalStack SQS poller (`src/bin/local_worker.rs`); both normalize
into `app::ObjectCreated` and call `DocumentUploadFinalizer` (`src/app.rs`, ports in
`src/ports.rs`, adapters in `src/outbound.rs`). Text and citation extraction is
`document_text_extractor`; the DOCX unzip/BOM pipeline is `docx_unzip_handler`.

## Recipes

- New upgraded office format: `s3_key::UpgradedOfficeFormat` → `upgraded_file_type` in
  `src/app.rs` → `documents::domain::legacy_office_upgrade`.

## Gotchas

- This Lambda is not the only writer of readiness: document storage's internal
  `upload-ready` route marks a just-uploaded document ready first when its uploader asks
  (an email attachment being opened). Both decide by `upload_alone_makes_ready` in
  `documents::domain::upload_finalize`; a type that needs work beyond its bytes (Markdown,
  Word) must be left out of it. The Lambda then finds such a document ready and still
  requests a legacy Office upgrade.
