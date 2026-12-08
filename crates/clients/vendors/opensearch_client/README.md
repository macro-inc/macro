# OpenSearch Client

This is a client for interacting with OpenSearch.

## Usage

```rust
use opensearch_client::OpensearchClient;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let url = std::env::var("OPENSEARCH_URL").context("OPENSEARCH_URL not set")?;
    let username = std::env::var("OPENSEARCH_USERNAME")?;
    let password = std::env::var("OPENSEARCH_PASSWORD")?;

    let client = OpensearchClient::new(url, username, password)?;

    Ok(())
}
```

## Examples

For more examples, see the [examples directory](./examples).

## Document cleanup

After writing a document, `delete_stale_document_chunks` preserves its parent
and current chunk IDs and routes the delete-by-query by document ID, as the
parent and chunk writes do. It does not force a refresh. Deleted chunks become
invisible after the index's next scheduled refresh. Cleanup only sees refreshed
chunks: one added and removed within a refresh interval can survive until a
later reindex. Full-document and owner deletion still force a refresh.

Each `delete_document_chunks_except` attempt is a child of the public cleanup
span. It records `document_id`, `kept`, `routing=document_id`, `refresh=false`,
`elapsed_ms`, HTTP `status`, and `outcome` (`success` or `failure`). When supplied,
`failure_type` records the OpenSearch exception name from `error.type` for a
non-2xx response or the first `failures[].cause.type` for a partial failure.
Reason text, IDs inside errors, and payloads are excluded. Available
response counters are `took` (milliseconds), `total`, `deleted`, `batches`,
`version_conflicts`, `timed_out`, `retries.search`, `retries.bulk`, and
`throttled_millis`. Missing counters stay absent. Response bodies and failure
reasons are not recorded; refusal classification still drives caller backoff.
Compare elapsed time with server `took` and retries to distinguish transport
waiting from server work. Partial failures and timeouts still fail cleanup.

The isolated multi-shard regression runs with
`DOCUMENT_CLEANUP_TEST_URL=http://127.0.0.1:<port> cargo test -p opensearch_client
stale_cleanup_multishard -- --ignored`. It creates and deletes its own index,
covering no-op cleanup, deleting cleanup, and visibility across refreshes.
