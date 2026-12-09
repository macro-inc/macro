# message_translation_outbound

The outbound adapters behind the core's ports: the Redis cache, the lexical-service masking, the Gemini translator and the feature-flag rollout. Family guide: [`message_translation`](../AGENTS.md).

## Map

- `redis_cache`: 24-hour cache of whole responses, keyed by preparation version, translator identity, message kind/id, format, target language and a hash of the stored content.
- `lexical_text_mask`: `LexicalTextMasking` calls `/text/mask` and `/text/unmask` (`lexical_client::text_mask`); any failure is `TranslationError::Preparation`.
- `gemini`: `GeminiTranslator` owns the prompt and reply parsing (`text` or `already_in_target`); usage-recorded Gemini 4 Hydrogen completions with provider-default thinking and content telemetry suppressed.
- `flag_rollout`: `FlagTranslationRollout` reads `TRANSLATION_FLAG` from the caller's PostHog flags; no client or a failed load is off.
