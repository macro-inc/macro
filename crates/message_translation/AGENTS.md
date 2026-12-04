# message_translation

Display-only message translation hosted by the cognition API. Callers supply text
they already possess, so authentication and per-user limits replace entity lookups.

## Scope

- `src/domain/service.rs` owns locale and size validation, SHA-256 cache identity, deduplication, retry, admission and ordered reconstruction.
- `src/inbound/axum_router.rs` extracts the acting user and applies a Redis-backed per-user hourly request limit before calling the domain service.
- `src/outbound/redis_cache.rs` expires cached translations after seven days; `gemini.rs` runs content-free, metered Gemini 3.8 Flash completions with thinking disabled (`thinkingBudget: 0`; this model rejects `thinkingLevel`).
- The cognition router mounts `/translate/segments`; its OpenAPI document is in `agent_harness_service`.
- Requests are capped at 256 KiB, 64 segments, 2,000 characters per segment, and 12,000 total characters; target locales come from `model_user::Language`.
- `src/domain/translation-prompt.txt` treats input as data and requires an ordered JSON string array. Only validated results enter the shared cache.
- `translate.segments` records counts, locale, model, cache hits/misses, and retries without content, including failed model attempts.
- Isolate every cache miss in its own model context (at most four concurrent calls); never let co-batched text influence another segment's cached translation.
- The intentionally shared cache permits timing inference for exact text guesses; callers receive no source text or identity metadata.

## Checks

- `cargo check -p message_translation` verifies the crate; `cargo test -p agent -p ai_usage` covers shared completion and metering behavior (leave SQLX_OFFLINE unset).
