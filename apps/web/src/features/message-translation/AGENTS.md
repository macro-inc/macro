# message-translation

## What it is

Display-only, viewer-language translation shared by channel messages and email bodies.
The `enable-message-translation` flag defaults off, including development.

## Start here

- `message-translation.tsx` composes the production client, identity, locale, and controls.
- `primitives/create-translation.ts` owns cancellation, batching, restoration, and stale-result fencing.
- `core/markdown-segments.ts` reads the exact StaticMarkdown AST; `primitives/html-target.ts` walks the email renderer's shadow tree.
- `context/markdown-translation-context.ts` shares one channel translation lifetime between its timestamp action and rendered body.
- `core/segments.ts` preserves whitespace, numbers, URLs, and emoji outside translated slices.

## Boundaries

- Never save translated text to a message, editor, query cache, or email body.
- `views/translation.tsx` takes explicit capabilities; the browser fixture uses the same views with synthetic responses.
- Keep mentions, code, links, attachments, DOM elements, and attributes intact; exclude CSS-hidden email subtrees from language detection and translation.
- Replace HTML text nodes directly; never parse model output as HTML or Markdown.
- Cancel and restore on content, viewer session, locale changes, and unmount.
- Keep Translate hidden while detection is pending, uncertain, or same-language; show it only for a confident language mismatch.
- Render `Message.Translation` beside centered timestamps in channel rows, standalone parents, and standalone replies; grouped rows and replies show a compact timestamp beside their action. Portal each email control into its own header, immediately before Reply, with matching 24px buttons and 14px icons outside the rendered body.
- Gate invitation-body translation on the original-email disclosure; closing it cancels translation and restores the hidden body. Suppress grouped hover timestamps when the row already shows one beside Translate.
- The cognition service owns authentication, metering, rate limits, and Redis caching.
- Compare detection confidence against the viewer's language, not the runner-up language, and scale score gaps by sampled length so long foreign emails remain eligible.
- The detector uses lazy `franc` 6.2.0 (about 117 KB gzip); `tinyld/light` is about 34 KB but omits Danish, Indonesian, and Vietnamese.

## Checks

- From `apps/web`: `bun run test -- src/features/message-translation`.
- From `apps/web`: `bunx playwright test --config src/features/message-translation/browser-test/playwright.config.ts`.
- The browser fixture uses real renderers and injected translations, not authenticated model calls.
- Use `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` for a system Chromium when downloaded browser libraries are unavailable.
- Exercise desktop and touch: aligned timestamp actions, per-email actions before Reply, translate, Show original, failure, long-email batches, and flag off.
- Verify markup/resources and outbound trace propagation remain intact.
