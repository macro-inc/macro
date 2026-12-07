# message_translation

Display-only, whole-message translation hosted by cognition. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Scope

- `POST /translate {message: {type, id}, targetLanguage}` → `{alreadyInTarget, format, content}`. The client sends nothing else; `agent_harness_service` owns OpenAPI.
- `TranslationSource` checks access and loads the stored content on every request, cache hits included: channel Markdown; email `body_macro` (Markdown), else sanitized HTML, else `body_text` (Markdown), the order the email view renders.
- Email HTML first goes to the lexical service's `/email/translation-regions` (`ProtectedRegions`), which swaps signatures, quoted history and hidden content for `<x p="N">` (table parts: emptied, `x-p="N"`). They are never sent and come back verbatim; a region lost or doubled by parsing fails preparation. If the service is down, the translation fails. Email Markdown protects `>` quotes and everything from a `--` line itself. Bump `PREPARATION_VERSION` when either rule set changes.
- `core` prepares, checks and rebuilds; `TranslationService` owns everything provider-independent (bounds, cache, parts, at most 4 concurrent calls, one retry per part for a provider error or an unusable reply). Non-billable (`NON_BILLABLE_AI_FEATURES`): never admitted or counted; usage still recorded per attempt. A part over twice the 12k budget is `TooLong` before any call; the first part that fails twice cancels the rest and fails the message. A cache outage only costs calls. `alreadyInTarget` only when every part says so; a message with no letters outside placeholders gets it without a call.
- Rebuilds parse the reply with a real parser and write only original tags, attributes and placeholders, so a reply can change text but never layout. Email output is sanitized again.
- `translation.translate` records kind, id, format, cache hit, parts, characters before/after, placeholders, provider latency, retries and outcome; no content.

## Providers

Gemini is the only `Translator`: one part (Markdown or the compact HTML of `core/html.rs`, both with `<xN/>` placeholders) in, translated text or already-in-target out. A future Google Cloud Translation adapter would implement the same port in `outbound`:

- HTML: send the part as `text/html`, turning `<xN/>` into `<span translate="no">` and back; the rebuild check stays as is.
- Markdown: render to HTML with the lexical service's `/html`, translate as above, and convert back with a new HTML→Markdown lexical endpoint.
- Its detected source language can answer already-in-target.

No config, URL or Doppler key exists for it yet.

## Checks

Run `cargo test -p message_translation_core` (fixtures through good and bad fake translators, the service flow, characters sent) and clippy on the three layers. Bump `PREPARATION_VERSION` when preparation changes and a translator's `IDENTITY.version` when its prompt or parsing does.
