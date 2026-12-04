# message_translation

Display-only, message-scoped translation hosted by the cognition API.

## Scope

- `src/domain/service.rs` owns source authorization orchestration, request validation, message-scoped cache identity, deduplication, batching, retries, admission, and ordered results.
- `TranslationSource` must resolve the actual parent and verify current view access through the owning message/email services before returning canonical stored text; repeat this check on cache hits so deleted or inaccessible messages cannot reuse entries.
- `src/domain/source_text.rs` projects Markdown and HTML into display text only for source validation; omit decorative mention labels, preserve literal code/link labels, and exclude hidden email previews and reject clipped bounded HTML parses.
- `src/domain/validation.rs` reconstructs submitted pieces literally and validates exact-once ordered placeholders, anchors, empty formatting slots, and nonempty translated prose.
- `src/inbound/axum_router.rs` extracts the acting user and applies the Redis-backed per-user hourly request limit; it never decides entity access.
- `src/outbound/redis_cache.rs` expires each message-scoped piece after 24 hours; keys include message type/id, target language, piece content, prompt version, and model.
- `gemini.rs` makes content-free, metered Gemini 4 Hydrogen completions with provider-default thinking parameters.
- The cognition router mounts `/translate/segments`; its OpenAPI document is in `agent_harness_service`.
- Requests contain `{message, pieces, targetLanguage}` and are capped at 256 KiB, 64 pieces, 2,000 template characters per piece, and 12,000 template characters per batch; protected originals count toward the body bound, not the template bound.
- Send all uncached pieces in one numbered model batch with one system prompt; validate the entire response before any cache write and retry the whole batch once on malformed output.
- Share the four-call concurrency bound across requests; every model attempt receives admission and usage metering.
- `translate.segments` records message IDs, counts, locale, model, cache hits/misses, and retries without content.

## Checks

- `cargo check -p message_translation` verifies the crate; `cargo test -p agent -p ai_usage` covers shared completion and metering behavior (leave SQLX_OFFLINE unset).
- Exercise source authorization, deleted messages, source-membership rejection, placeholder mismatch, batching, and cache hits through the cognition route without persisting translated text.
