# message_translation_outbound

The outbound adapters behind the core's ports: the Redis cache, the lexical-service regions and the Gemini translator. Family guide: [`message_translation`](../AGENTS.md).

## Map

- `redis_cache`: 24-hour cache of whole responses, keyed by preparation version, translator identity, message kind/id, format, target language and a hash of the stored content.
- `lexical_regions`: `LexicalProtectedRegions` calls `/email/translation-regions`; any failure is `TranslationError::Preparation`.
- `gemini`: `GeminiTranslator` owns the prompt and reply parsing (`text` or `already_in_target`); usage-recorded Gemini 4 Hydrogen completions with provider-default thinking and content telemetry suppressed.
