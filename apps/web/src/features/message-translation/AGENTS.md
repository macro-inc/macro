# message-translation

Display-only channel/email translation behind `enable-message-translation`. The server does the work; see [`message_translation`](../../../../../crates/ai/primitives/message_translation/AGENTS.md).

## Map

- `core/detect-language.ts`, `primitives/language-detection.ts`: idle-time detection with lazy `eld/extrasmall`, memoized per message id and content hash; never over the network or in the main bundle. `emailDetectionText` drops signatures, quoted history, hidden text and code with the `@macro-inc/email-renderer` rules.
- `primitives/create-translation.ts`: offer, request, cancellation, toggling and telemetry. `create-message-translation.ts` owns a row's translated Markdown; `create-email-translation.ts` hands translated HTML to the email body renderer.
- `queries/translate-message.ts`: `POST /translate` with the message kind/id and target language only.

## Contract

- Offer per `shouldOfferTranslation`. `alreadyInTarget` keeps the original with a toast; a failure or a reply in a format the surface does not render keeps it with an error toast.
- Channel rows render the translated Markdown through `StaticMarkdown`, after the same `display` transform as the original (agent session chrome); Show original renders the stored Markdown.
- Email renders the format the server translates: Macro Markdown when the message has `body_macro` (so its full HTML view has no control), otherwise the translated sanitized HTML through the existing email body view.
- Cancel and restore on content, message, session or locale change and unmount. Controls sit beside timestamps or before each email's Reply; invitation controls hide with their body.

## Checks

Run web checks and the translation tests in `LexicalMarkdown/utils/markdown-sections.test.ts` (extend only): offering, detection text, show/restore, replaced messages, already-in-target, format mismatch.
