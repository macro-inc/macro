# message_translation_core

The domain: request and response models, ports, validation, compaction and the translation service. No I/O. Family guide: [`message_translation`](../AGENTS.md).

## Map

- `service`: authorization, validation, cache identity, batching, retries, admission and ordered results.
- `translator`: the provider port and its compact HTML contract.
- `compact`: request blocks to the compact format and replies back, by index.
- `source_text`: stored Markdown (the app's extensions, no smart punctuation) and HTML projected to plain text for the stored-source check; composer links become their label, other mentions are omitted.
- `validation`: the wire-format and key-tree checks for requests and restored replies.
