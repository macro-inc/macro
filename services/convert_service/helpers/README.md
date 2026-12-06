# Convert Service Helpers

This directory contains helper functions for the Convert Service.

## Backfill

The backfill script is used to backfill the Convert Service with docx files.

### Running the backfill script

To run the backfill script, you need to provide the following environment variables:

- `BASE_URL`: Convert service origin with no trailing slash. On the gateway that is `https://dev-gateway.macro.com/convert` or `https://gateway.macro.com/convert`.
- `INTERNAL_API_KEY`: The internal API key for the Convert Service.
- `LIMIT`: The maximum number of documents to backfill.
- `OFFSET`: The offset to start backfilling from.

You can run the backfill script using the following command:

```bash
bun backfill
```

This script will continuously backfill the Convert Service with docx files until there are no more documents to backfill.

The script pages over every live, uploaded DOCX, newest edit first. That
order shifts whenever a document is edited, so `LIMIT` and `OFFSET` cannot
pick out particular documents.

### Converting named documents

To convert particular documents again (a customer's files that failed during
an outage), send their ids instead of a page:

```bash
curl -X POST "$BASE_URL/internal/backfill/docx" \
  -H "x-internal-auth-key: $INTERNAL_API_KEY" \
  -H 'Content-Type: application/json' \
  -d '{"document_ids": ["<document id>", "..."]}'
```

It takes 1 to 100 ids and ignores `limit` and `offset`. Each live, uploaded
DOCX among them is rebuilt from its stored parts and queued for conversion,
unless its converted PDF already exists. The answer lists every id under
`enqueued`, `skipped`, `failed` or `not_found`:

- `skipped`: nothing was queued. The converted PDF already exists, the
  document has no stored parts, or a stored part could not be read from S3.
  The service's logs say which; send the id again after a read failure.
- `failed`: the document could not be checked, rebuilt or queued (see the
  service's logs).
- `not_found`: missing, in the trash, never uploaded or unzipped, or not a
  DOCX.
