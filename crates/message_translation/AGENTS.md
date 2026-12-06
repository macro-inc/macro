# message_translation

Display-only, message-scoped translation hosted by the cognition API.

## Scope

- `src/domain/service.rs` owns source authorization orchestration, request validation, message-scoped cache identity, deduplication, batching, retries, admission, and ordered results.
- `TranslationSource` must resolve the actual parent and verify current view access through the owning message/email services before returning canonical stored text; repeat this check on cache hits so deleted or inaccessible messages cannot reuse entries.
- `src/domain/source_text.rs` checks stored Markdown/HTML membership, not computed CSS visibility; omit decorative mentions, preserve literal code/link labels, skip inline-hidden elements, and reject clipped HTML parses.
- `src/domain/validation.rs` validates one keyed `<p>` per block, exact-once inline keys and link ancestry, and source text runs without joining prose across atom boundaries. It strips untrusted output attributes and unknown tags, retaining text only.
- `src/inbound/axum_router.rs` extracts the acting user and applies the Redis-backed per-user hourly request limit; it never decides entity access.
- `src/outbound/redis_cache.rs` expires each message-scoped block after 24 hours; keys include message type/id, target language, block content, prompt version, and model.
- `gemini.rs` makes content-free, metered Gemini 4 Hydrogen completions with provider-default thinking parameters.
- The cognition router mounts `/translate/segments`; its OpenAPI document is in `agent_harness_service`.
- Requests contain `{message, blocks, targetLanguage}` with each block rooted at `<p k="bN">`. Enforce the character budget from [the feature contract](../../apps/web/src/features/message-translation/AGENTS.md#contract) before reading the source.
- Send all uncached blocks in one numbered model batch with one system prompt. Retry malformed response envelopes once; return the original block for each invalid result without discarding valid siblings or caching failures.
- Share the four-call concurrency bound across requests; every model attempt receives admission and usage metering.
- `translate.segments` records message IDs, block/failed counts, locale, model, cache hits/misses, and retries without content.

## Checks

- `cargo check -p message_translation` verifies the crate; `cargo test -p agent -p ai_usage` covers shared completion and metering behavior (leave SQLX_OFFLINE unset).
- Exercise source authorization, deleted messages, source-membership rejection, invalid keys, batching, partial failure, and cache hits through the cognition route without persisting translated text.
