# message-translation

Display-only channel/email translation; `enable-message-translation` defaults off.

## Map

- `core/translation-nodes.ts`: the Lexical node registry (`translate | atom | skip`), also the exclusion list counted per rule id. `core/email-exclusions.ts` holds the email rules in the same `{id, match, mode}` shape, reusing `@macro-inc/email-renderer` detectors.
- `core/translation-html.ts`: `normalize`, the one wire format (text, b/i/s/u, empty `span[k]`, `a[k]`) for outgoing exports, model replies and email. It builds fresh nodes and never inserts parsed DOM.
- `primitives/translation-editor.ts`: parse Markdown and citations as StaticMarkdown does, export once with `html.export` overrides that key leaf blocks (`data-block`), links and atoms by Lexical node key, and rebuild a private state with `html.import` overrides that map keys back to original nodes.
- `primitives/html-target.ts`: the same shape on a detached copy of sanitized email HTML; the translated copy goes to the existing email renderer, never live shadow DOM.
- `primitives/create-translation.ts`: availability, cancellation, batches, apply and telemetry; `create-message-translation.ts` owns a row's translation, passed to the timestamp action and body through props.

## Contract

- A unit is a leaf text block: a block whose children are all inline. Email also wraps loose inline runs beside blocks in a neutral span, sends every inline element except bare b/i/s/u as a keyed link (a chain of wrappers that each hold only the next, like a link around a styled span, is one), and never nests two (HTML parsers split nested anchors). Blocks without letters are not sent.
- Read stored `detected_language`; show the action only when `isDifferentLanguage` (language or script) holds. Never detect in the browser or persist translated content.
- Send message kind/id with every request; the server checks access and stored source and validates replies (keys exactly once, link contents kept). A null block keeps its original; the client only normalizes.
- Render one `StaticLexical` or `StaticMarkdown`, never both; Show original renders the original Markdown or email string.
- Budget: batches fill to 12,000 UTF-16 units of compact block-array JSON (`MAX_BATCH_CHARACTERS`, client and server); a larger block goes alone and the server accepts it.
- Cancel and restore on content, message, session, locale changes and unmount. Keep controls beside timestamps or before each email's Reply; hide invitation controls with their body.

## Add a node or rule

New Lexical nodes need nothing: unlisted inline nodes become atoms, block decorators skip, and element blocks are containers (leaf blocks when all children are inline). Add a type-keyed rule to `translationNodeRules` only to translate an inline node's text (as for links), make text an atom (inline code), or skip an element block (code). Add email rules to `emailExclusionRules`; the first match wins.

## Checks

Run web checks and the translation tests in `LexicalMarkdown/utils/markdown-sections.test.ts`; extend them only. Verify original restoration, null-block isolation, link/atom preservation, safe defaults and exclusions.
