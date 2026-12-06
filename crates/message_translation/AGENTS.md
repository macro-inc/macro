# message_translation

Display-only, message-scoped translation hosted by the cognition API.

## Scope

- `domain/service.rs` owns source authorization, validation, cache identity, deduplication, batching, retries, admission and ordered results.
- `TranslationSource` resolves the real parent and current access through owning message/email services before returning stored text. Repeat on cache hits so deleted or inaccessible messages cannot reuse entries.
- `domain/source_text.rs` projects stored Markdown/HTML, not computed CSS; omit decorative mentions, retain literal code/link labels, skip inline-hidden elements and reject clipped parses.
- `domain/validation.rs` alone validates one keyed `<p>` per block, exact-once keys, link ancestry and stored text runs without joining prose across atoms. Strip untrusted attributes and unknown markup. Clients clean DOM, not model contracts.
- `inbound/axum_router.rs` authenticates and applies the Redis-backed per-user hourly limit; it never decides entity access.
- `outbound/redis_cache.rs` expires blocks after 24 hours; keys include message kind/id, target language, block, prompt version and model.
- `outbound/gemini.rs` makes content-free, metered Gemini 4 Hydrogen completions with provider-default thinking.
- Cognition mounts `/translate/segments`; `agent_harness_service` owns OpenAPI. Requests contain `{message, blocks, targetLanguage}`. Enforce the [feature budget](../../apps/web/src/features/message-translation/AGENTS.md#contract) before source reads.
- Send uncached blocks in one numbered model batch with one system prompt. Retry malformed envelopes once. Return cleaned HTML or `null` per block, in input order; never cache failures or discard valid siblings.
- Share the four-call concurrency bound across requests; admit and meter every attempt.
- `translate.segments` records IDs, counts, locale, model, cache hits/misses and retries, never content.

## Add a node

Add a rule to the feature's `translationNodeRules` only to override safe defaults: translate text, preserve inline atoms, skip block decorators. Server source/key validation stays authoritative.

## Checks

Run `cargo check -p message_translation` and shared completion/metering tests with `cargo test -p agent -p ai_usage` (SQLX_OFFLINE unset). Exercise authorization, deletion, stored-source rejection, invalid keys, batching, partial failure and cache hits through cognition without persisting output. Extend existing tests only.
