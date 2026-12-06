# message_translation_outbound

The outbound adapters behind the core's ports: the Redis cache and the metered Gemini model. Family guide: [`message_translation`](../AGENTS.md).

## Map

- `redis_cache`: 24-hour block cache.
- `gemini`: metered completions with content telemetry suppressed.
