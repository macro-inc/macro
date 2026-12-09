# message_translation_core

The domain: request and response models, ports and the translation service. No I/O. Family guide: [`message_translation`](../AGENTS.md).

## Map

- `service`: the rollout gate via `TranslationRollout` (first), access via `TranslationSource`, masking via `TextMasking`, cache identity, parts, concurrency, retries and the span.
- `translator`: the provider port (`Translator`, one part per call) and `TranslatedPart`.
