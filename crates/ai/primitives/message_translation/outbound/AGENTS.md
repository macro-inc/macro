# message_translation_outbound

The outbound adapters behind the core's ports: the Redis cache and the Gemini translator. Family guide: [`message_translation`](../AGENTS.md).

## Map

- `redis_cache`: 24-hour block cache, keyed by message kind/id, target language, block, compact version and translator identity.
- `gemini`: `GeminiTranslator` owns the prompt, the numbered JSON batch and reply parsing (`already_in_target`); metered Gemini 4 Hydrogen completions with provider-default thinking and content telemetry suppressed.
