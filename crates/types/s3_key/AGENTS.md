# s3_key

S3 key building and parsing for every cloud-storage bucket: documents, bulk uploads,
Slack imports and static files. One key type per bucket, each with a build/parse pair
and a roundtrip test; `src/document_key.rs` is the model the others follow. Bucket
names and S3 calls → `s3_client`.

## Gotchas

- The owner segment is an encoded principal string, not a raw id (see
  `build_cloud_storage_bucket_document_key`); never hand-roll owner encoding.
- The DOCX staging bucket's upgraded-upload key is `{bom}.upgraded[.{trace}].docx`; a
  kept original is `original.docx`.
