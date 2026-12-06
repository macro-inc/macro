# message-translation

Display-only channel/email translation; `enable-message-translation` defaults off.

## Map

- `core/translation-nodes.ts` is the node registry and exclusion policy.
- `primitives/translation-editor.ts` builds Lexical HTML export/import overrides from that registry, parses Markdown on demand with the existing parser, and rebuilds a private state.
- `primitives/create-message-translation.ts` owns the row's translation; pass it to the timestamp action and body through props, never a translation context or hidden renderer.
- `primitives/html-target.ts` walks a detached sanitized email copy with one TreeWalker; it serializes translated leaves for the existing email renderer, never changes live shadow DOM.
- `core/translation-html.ts` only cleans inert reply DOM; `queries/translate-segments.ts` owns the shared character budget and native Range splits.
- `primitives/create-translation.ts` owns cancellation, batches, and restoration.

## Contract

- Read stored `detected_language`; unknown/same-language messages have no action. Never detect in the browser or persist translated content.
- Send message kind/id with every request; the server checks access and stored source before cache/model work.
- Export via Lexical's `html.export`, then send flat keyed paragraphs, not list/table structure. Link labels translate without exposing destinations; empty keyed atoms preserve originals.
- Validate keys and link ancestry only on the server. A null response block means keep original; the client only allow-lists formatting and keyed links/atoms before import.
- Rebuild messages with `html.import` copies of original nodes and render one `StaticLexical` or `StaticMarkdown`, never both. Existing non-translation state capture remains available to AI consumers.
- Rebuild email copies with original inline attributes and use normal `prepareEmailBody`/mounting. Show original renders the original input string.
- Budget compact block-array JSON at 12,000 UTF-16 units on client and server. Split long paragraphs at spaces with native DOM ranges, preserving balanced tags and surrogate pairs.
- Cancel and restore on content, message, session, locale changes and unmount. Keep controls beside timestamps or before each email's Reply; hide invitation controls with their body.

## Add a node

Add one stable-id, type-keyed rule to `translationNodeRules` only to override defaults. Text/link/text blocks translate; unlisted inline nodes become atoms, unlisted block elements expose children, and block decorators skip. Email rules use the same `{id, match, mode}` shape and reuse renderer exclusions. Record per-rule skip/atom counts without content.

## Checks

Run web checks and affected channel, email-message, LexicalMarkdown, i18n and email-renderer tests. Extend existing tests only. Verify original restoration, null-block isolation, link/atom preservation, safe defaults, exclusions and long-block budgets. Skip browsers only when explicitly instructed.
