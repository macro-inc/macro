# message_translation_core

The domain: request and response models, ports, validation and the translation service. No I/O. Family guide: [`message_translation`](../AGENTS.md).

## Map

- `service`: authorization, validation, cache identity, batching, retries, admission and ordered results.
- `source_text`: stored Markdown and HTML projected to plain text for the stored-source check.
- `validation`: the wire-format and key-tree checks for requests and model replies.
