# message_translation

Display-only, message-scoped translation hosted by cognition. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Scope

- `core` `service.rs` owns everything provider-independent: authorization, bounds, validation, compaction, cache identity, deduplication, batching, retries, admission, ordered results.
- `TranslationSource` resolves the real parent and current access via the owning message/email services; repeat on cache hits so deleted or inaccessible messages reuse nothing.
- `core` `validation.rs`: each request block is strictly the client wire format and its text runs between placeholders occur in order in one stored source, so the endpoint is not a free translator; restored replies keep every key exactly once with the same tag, link ancestor and non-empty link contents.
- `core` `compact.rs` turns a block into what the translator sees: indexed `<a i>` links and `<x i/>` placeholders for atoms and URLs, no other attributes, collapsed whitespace. It restores replies by index and fails a block whose indexes differ. Letterless blocks return unchanged without a call.
- Plug in a provider by implementing `Translator` (compact HTML in; translated HTML or already-in-target, plus the detected language if known, out) in `outbound` and wiring it in cognition. Gemini is the only adapter.
- `inbound` `axum_router.rs` authenticates and rate-limits per user; never decides entity access.
- Cognition mounts `/translate/segments`; `agent_harness_service` owns OpenAPI. Requests are `{message, blocks, targetLanguage}`, replies `{alreadyInTarget, blocks}`. Already-in-target blocks are cached as themselves. Enforce the [feature budget](../../../../apps/web/src/features/message-translation/AGENTS.md#contract) before source reads; a single block may exceed it.
- Send uncached blocks in one batch. Retry an unusable reply once. Return validated HTML or `null` per block, in input order; never cache failures or discard valid siblings.
- Share the four-call bound across requests; admit, meter each attempt.
- `translate.segments` records IDs, counts, sent characters, skipped blocks, locale, model, cache hits/misses, retries, `already_in_target`; no content.

## Add a node

Node rules live in the web feature's registry; see its [AGENTS.md](../../../../apps/web/src/features/message-translation/AGENTS.md#add-a-node-or-rule). The client wire format is fixed: text, attribute-free b/strong/i/em/s/del/strike/u, `span[k]` placeholders and `a[k]` links. Bump `COMPACT_VERSION` when the compact format changes, and a translator's `IDENTITY.version` when its prompt or parsing does.

## Checks

Run `cargo check -p message_translation_{core,inbound,outbound}`, `cargo test -p agent_loop -p ai_usage_core` (SQLX_OFFLINE unset). Exercise authorization, deletion, stored-source checks, bad keys, batching, partial failure, cache hits through cognition without persisting output. Extend existing tests only.
