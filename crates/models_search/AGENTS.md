# models_search

Wire models for OpenSearch full-text results, one module per indexed entity
kind, joined in `src/unified.rs` (`UnifiedSearchResponse`). Query and index
logic belong to `search_service` and `search_processing_service`; indexed
document models to `models_opensearch`.

## Gotchas

- An indexed `owner_id` is the owner's canonical principal string ("Mine"
  filters compare it directly); preserve prefixes like `bot|` when indexing.
