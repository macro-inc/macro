# message-translation

Display-only channel/email translation; `enable-message-translation` defaults off.

## Map

- `core/blocks.ts` owns flat keyed block planning and the inert, allow-listed reply reader.
- `core/segments.ts` batches compact JSON under one character budget.
- `primitives/markdown-target.ts` copies a parsed state and imports cleaned blocks into a separate static editor; `StaticLexical` renders the copy.
- `primitives/html-target.ts` replaces only email leaf children, using original inline clones and text nodes.
- `primitives/create-translation.ts` owns cancellation, batches, and restoration.

## Contract

- Read stored `detected_language`; unknown/same-language messages have no action. Never detect in the browser or persist translated content.
- Send message kind/id with every request; the server checks current access and stored text before cache/model work.
- Send flat `<p k="bN">` blocks, never table/list/layout structure. Escape text; formatting has no attributes, links retain labels but no URLs, and keyed empty atoms retain original nodes.
- Validate every block/inline key exactly once and preserve link ancestry. Read model output only through `DOMParser` and the span allow-list; never insert parsed model DOM or trust model attributes.
- Keep each invalid block original while applying valid neighbours. Copy original Lexical atoms/links; email layout stays mounted and Show original restores saved children.
- Use one client/server budget: 12,000 UTF-16 units in compact JSON for the blocks array, including escaping. At most three UTF-8 bytes per unit leaves room under the 256 KiB HTTP body limit.
- Cut long blocks at the last space outside tags; balance formatting and never split a surrogate pair. Give split link copies distinct keys that map to the original link.
- Cancel and restore on content, message, session, locale changes, and unmount.
- Keep channel controls beside timestamps and each email control before Reply; invitation controls require the original-body disclosure.

## Exclusion rules

Add one `{id, match, mode}` entry to `core/lexical-exclusions.ts` or `core/email-exclusions.ts`; use a stable content-free id. `skip` leaves a subtree untouched; `atom` sends an empty key and restores the original. Nested exclusions remain opaque atoms when an enclosing inline run translates. Never put source text into ids or telemetry.
Lexical rules cover mentions, code, equations, breaks, and decorators. Email reuses signature/quote detection, adds delimiters and Outlook reply headers, skips hidden subtrees, and makes code, breaks, resources and explicit exclusions atoms.

## Checks

Run `bun run check` and the channel, email-message, LexicalMarkdown and i18n unit suites from `apps/web`. Extend existing test files only. Check exact restoration, invalid-block isolation, key movement, original URLs/atoms, exclusions, and balanced long-block batches. Record per-batch block/failure counts and per-rule skip/atom counts without content.
