# message_translation

Display-only, whole-message translation hosted by cognition. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Scope

- `POST /translate {message: {type, id}, targetLanguage}` → `{alreadyInTarget, format, content}`. The client sends nothing else; `agent_harness_service` owns OpenAPI.
- `TranslationRollout` gates every request first on `enable-message-translation` (the web flag's key) for the caller; off, unreadable or without a PostHog key is `Disabled`, a 404.
- `TranslationSource` checks access and loads the stored content on every request, cache hits included: channel Markdown; email `body_macro` (Markdown), else sanitized HTML, else `body_text` (Markdown), the order the email view renders.
- Masking lives in the lexical service (`/text/mask`, `/text/unmask`, `TextMasking`): channel Markdown is `markdown`, email Markdown `email-markdown` (also keys `>` quotes and the `--` signature), email HTML `email-html`. Parts carry `<ZQxxxx/>` content-hash keys and HTML elements only `k`; unmask masks the original again (nothing stored), checks that only text changed and restores it. If the service is down, the translation fails. Bump `PREPARATION_VERSION` when its rules change.
- `TranslationService` owns orchestration: bounds, cache, at most 4 concurrent calls, one retry per part for a provider error or an unreadable reply, and one more for each part unmask reports in `failedParts`. Non-billable (`NON_BILLABLE_AI_FEATURES`): never admitted or counted; usage still recorded per attempt. A part over twice the 12k budget is `TooLong` before any call; a part that still fails fails the message. A cache outage only costs calls. `alreadyInTarget` only when every part says so; a part with no letters outside tags and keys is not sent.
- Restored email HTML is sanitized again (`sanitize_html_fragment`).
- `translation.translate` records kind, id, format, cache hit, parts, characters before/after, placeholders, provider latency, retries and outcome; no content.

## Providers

Gemini is the only `Translator`: one masked part in, translated text or already-in-target out; a cut-off answer is a provider error (`complete_without_truncation`). A Google Cloud Translation adapter would implement the same port in `outbound` (no config exists yet):

- HTML: send the part as `text/html`, `<ZQxxxx/>` as `<span translate="no">` and back.
- Markdown: render to HTML with the lexical `/html`, translate, and convert back with a new HTML→Markdown endpoint.
- Its detected source language can answer already-in-target.

## Checks

Run `just rust-test -p` on the three layers (service flow and rollout with fakes), the lexical service's tests (masking round trips through good and bad fake translators) and clippy on the three layers. Bump `PREPARATION_VERSION` when masking changes and a translator's `IDENTITY.version` when its prompt or parsing does.
