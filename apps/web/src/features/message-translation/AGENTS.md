# message-translation

## What it is

Display-only channel/email translation.
The `enable-message-translation` flag defaults off, including development.

## Start here

- `message-translation.tsx` composes the production client, identity, locale, and controls.
- `primitives/create-translation.ts` runs batching and reversible text replacement.
- `core/translation-machine.ts` owns lifecycle, cancellation, and stale-result fencing.
- `core/markdown-segments.ts` reads StaticMarkdown's AST; `primitives/html-target.ts` walks the email shadow tree.
- `core/segments.ts` groups paragraphs using numbered placeholders for protected text and formatting.
- `context/markdown-translation-context.ts` shares channel action/body lifetime.

## Boundaries

- Never save translated text to a message, editor, query cache, or email body.
- Read `detected_language` from stored message metadata; unknown or same-language content has no Translate action, and there is no client detection or fallback.
- Send the message kind/id with every request; the server verifies current access and that restored pieces occur in the stored message before reading its scoped cache or calling the model.
- Preserve numbers, URLs, addresses, emoji, mentions, code, links, DOM elements, and attributes with exact-once ordered placeholders.
- Keep paragraph context across inline text nodes; split long paragraphs at the last space before the chunk limit, never inside a numbered token or surrogate pair.
- Use one client/server budget: 12,000 UTF-16 units for the compact JSON pieces array, including protected originals and escaping; at most three UTF-8 bytes per unit leaves room below the 256 KiB HTTP body limit.
- Collect HTML targets only after their host connects; skip hidden subtrees, evaluate inheritable visibility at text nodes, and never parse model output as markup.
- Cancel and restore on content, message, viewer session, locale changes, and unmount.
- Render `Message.Translation` beside centered timestamps in channel rows, standalone parents, and standalone replies; grouped rows and replies show a compact timestamp beside their action.
- Portal each email control into its own header, immediately before Reply, with matching 24px buttons and 14px icons outside the rendered body.
- Gate invitation translation on its disclosure; closing cancels and restores.
- Suppress duplicate grouped hover timestamps.
- The cognition service owns authorization, metering, rate limits, one model request per batch, and 24-hour message-scoped caching.

## Checks

- From `apps/web`: `bun run check` and `bun run test -- src/features/channel src/features/email-message src/lib/core/component/LexicalMarkdown src/lib/i18n`.
- Exercise desktop and touch: aligned timestamp actions, per-email actions before Reply, translate, Show original, failure, long-email batches, unknown language, and flag off.
- Verify markup/resources and outbound trace propagation remain intact.
