# message-translation

Display-only channel/email translation behind `enable-message-translation`. The server does the work; see [`message_translation`](../../../../../crates/ai/primitives/message_translation/AGENTS.md).

## Flag

- Off by default. Surfaces import only `message-translation.tsx`; `TranslationProvider` reads the flag for a translatable source and lazy-loads `implementation.ts` once it is on. While off every scope reads as untranslated; keep shared surfaces unchanged on that path.
- `POST /translate` answers 404 unless the same flag is on for the caller. Locally: `VITE_ENABLE_MESSAGE_TRANSLATION=true` in `apps/web/.env.local`, plus the PostHog flag for your user with `environment = local` (the harness needs its PostHog key).

## Scopes

- `Message.Root` scopes each live channel message (no source while it is edited, so the original shows); `EmailMessageView` scopes an expanded email's header and body. Renderers read `useTranslation().content()` and otherwise render as before; `TranslationControl` (`Message.Translation`) shows only while offered. No translation props.
- Viewer-only: the translation lives only in the scope's signal. Anything sent or saved (replies, forwards, quotes, drafts, edit, copy, tasks, agent context) reads the stored message. A translated channel body carries `data-message-translated`, so reply previews (`browser-selection.ts`) use the stored text; put any new read of rendered text behind it.

## Map

- `core/detect-language.ts`, `primitives/language-detection.ts`: idle-time detection with lazy `eld/extrasmall`, memoized per message and content; `emailDetectionText` drops signatures, quotes, hidden text and code.
- `primitives/create-translation.ts`: offer, request, cancel, toggle and telemetry for one `TranslationSource`; `create-scope-translation.ts` holds the translated content.

## Contract

- `alreadyInTarget` keeps the original with a toast; a failure or a reply in another format keeps it with an error toast.
- Channel rows cut agent session chrome from the translation as from the original. Email translates the body on screen: `body_macro` Markdown (none while its full HTML is open), plain text as Markdown, else sanitized HTML; none behind an invitation card.
- Restore on source, session or locale change and unmount; a refreshed message with the same content keeps its translation.

## Checks

Extend the translation tests in `LexicalMarkdown/utils/markdown-sections.test.ts`, reply quoting in `channel/Thread/tests/message-actions.test.ts`, and email quotes in `email-compose/primitives/prepare-email-body.test.ts`.
