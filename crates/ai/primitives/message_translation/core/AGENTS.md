# message_translation_core

The domain: request and response models, ports, preparation, checks and the translation service. No I/O. Family guide: [`message_translation`](../AGENTS.md).

## Map

- `service`: access via `TranslationSource`, regions via `ProtectedRegions`, cache identity, parts, concurrency, retries, admission and the span.
- `translator`: the provider port (`Translator`, one part per call) and `TranslatedPart`.
- `markdown`: mention and link tags, code, images, bare URLs, link destinations and placeholder-like text to `<xN/>` (email: quotes and the signature too); parts at top-level blocks; a reply must keep the block shape and, per block, the same links, images, inline HTML, placeholders and URLs, and the same raw `](`, backslash escapes and `<` (the client's import reads those before unescaping).
- `html`: elements to `<tag i="N">`, letterless subtrees, opaque elements, regions and URLs to `<xN/>`, whitespace collapsed; letterless table elements stay as empty indexed elements so parsing never moves them. A reply must keep block elements in order and nesting, every placeholder once, and inline elements within their block.
- `text`: escaping, letters outside URLs, URL splitting (nom).
