# message_translation

Display-only, message-scoped translation hosted by cognition. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Scope

- `core` `service.rs`: authorization, validation, cache identity, deduplication, batching, retries, admission, ordered results.
- `TranslationSource` resolves the real parent and current access through owning message/email services before returning stored text. Repeat on cache hits so deleted or inaccessible messages cannot reuse entries.
- `core` `source_text.rs` projects stored Markdown (the app's extensions, no smart punctuation) and HTML to plain text; composer links become their label, other mentions are omitted, and code may stay since placeholders split the text into runs.
- `core` `validation.rs`: each request block is strictly the wire format (keys are short decimal ids; no comment, attribute or key carries text) and its text runs between placeholders occur in order in one stored source, so the endpoint is not a free translator; model output must keep every key exactly once with the same tag, link ancestor and non-empty link contents. The client normalizes markup itself.
- `inbound` `axum_router.rs` authenticates and applies the per-user hourly limit; never decides entity access.
- `outbound` `redis_cache.rs`: 24-hour entries keyed by message kind/id, target language, block, prompt version and model.
- `outbound` `gemini.rs`: metered Gemini 4 Hydrogen completions, provider-default thinking.
- Cognition mounts `/translate/segments`; `agent_harness_service` owns OpenAPI. Requests are `{message, blocks, targetLanguage}`; the model detects the source and may answer `{"already_in_target": true}` (cached as identity blocks). Replies are `{alreadyInTarget, blocks}`. Enforce the [feature budget](../../../../apps/web/src/features/message-translation/AGENTS.md#contract) before source reads; a single block may exceed it.
- Send uncached blocks in one numbered batch, one system prompt. Retry bad envelopes once. Return validated HTML or `null` per block, in input order; never cache failures or discard valid siblings.
- Share the four-call bound across requests; admit, meter each attempt.
- `translate.segments` records IDs, counts, locale, model, cache hits/misses, retries, `already_in_target`; no content.

## Add a node

Node rules live in the web feature's registry; see its [AGENTS.md](../../../../apps/web/src/features/message-translation/AGENTS.md#add-a-node-or-rule). The wire format here is fixed: text, attribute-free b/strong/i/em/s/del/strike/u, `span[k]` placeholders and `a[k]` links. Bump `PROMPT_VERSION` when it or the prompt changes.

## Checks

Run `cargo check -p message_translation_{core,inbound,outbound}`, `cargo test -p agent_loop -p ai_usage_core` (SQLX_OFFLINE unset). Exercise authorization, deletion, stored-source checks, bad keys, batching, partial failure, cache hits through cognition without persisting output. Extend existing tests only.
