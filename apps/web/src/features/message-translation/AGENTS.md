# message-translation

## What it is

Display-only, viewer-language translation shared by channel messages and email bodies.
The `enable-message-translation` flag defaults off, including development.

## Start here

- `message-translation.tsx` composes the production client, identity, locale, and controls.
- `primitives/create-translation.ts` owns cancellation, batching, restoration, and stale-result fencing.
- `core/translation-machine.ts` defines the pure lifecycle; the loading state owns cancellation and stale-result fencing.
- `core/markdown-segments.ts` reads the exact StaticMarkdown AST; `primitives/html-target.ts` walks the email renderer's shadow tree.
- `core/segments.ts` groups paragraph text across inline runs and uses numbered placeholders for protected text and formatting boundaries.
- `context/markdown-translation-context.ts` shares one channel translation lifetime between its timestamp action and rendered body.

## Boundaries

- Never save translated text to a message, editor, query cache, or email body.
- Read `detected_language` from stored message metadata; unknown or same-language content has no Translate action, and there is no client detection or fallback.
- Send the message kind/id with every request; the server verifies current access and that restored pieces occur in the stored message before reading its scoped cache or calling the model.
- Preserve numbers, URLs, addresses, emoji, mentions, code, links, DOM elements, and attributes with exact-once ordered placeholders.
- Keep paragraph context across inline text nodes; split long paragraphs at sentence/word boundaries, not at protected text or inline formatting.
- Collect HTML targets only after their host connects; skip hidden subtrees, evaluate inheritable visibility at text nodes, and never parse model output as markup.
- Cancel and restore on content, message, viewer session, locale changes, and unmount.
- Render `Message.Translation` beside centered timestamps in channel rows, standalone parents, and standalone replies; grouped rows and replies show a compact timestamp beside their action.
- Portal each email control into its own header, immediately before Reply, with matching 24px buttons and 14px icons outside the rendered body.
- Gate invitation-body translation on the original-email disclosure; closing it cancels translation and restores the hidden body.
- Suppress grouped hover timestamps when the row already shows one beside Translate.
- The cognition service owns authorization, metering, rate limits, one model request per batch, and 24-hour message-scoped caching.

## Checks

- From `apps/web`: `bun run check` and `bun run test -- src/features/channel src/features/email-message src/lib/core/component/LexicalMarkdown src/lib/i18n`.
- Exercise desktop and touch: aligned timestamp actions, per-email actions before Reply, translate, Show original, failure, long-email batches, unknown language, and flag off.
- Verify markup/resources and outbound trace propagation remain intact.
