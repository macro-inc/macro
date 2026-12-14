# email_utils

Provider-neutral email text handling with no I/O: HTML sanitization, bounded parsing,
reply-quote stripping, body-to-text, contact name normalization and generic-address
checks. Used across email crates, `services/email_service` and `services/calendar_service`.

## Recipes

- Sanitizer rule: `src/sanitizer.rs` → `src/sanitizer/test.rs`.
- Reply-stripping heuristic: `src/body_replyless/html_parser.rs` or
  `plaintext_parser.rs` → `src/body_replyless/test.rs`.

## Checks

- `just rust-test -p email_utils` (`tests/text_conversion_memory.rs` measures the memory peak
  of each parse and conversion limit).

## Gotchas

- `src/inline_images.rs` ports the web thread's inline-image rule (`inline-images.ts`), JS
  regex semantics included; change both with their shared `inline-images-cases.json`.

- Sanitization is an XSS boundary: every HTML body reaching `body_html_sanitized` passes
  through `sanitize_email_html`, `sanitize_authored_html` or `sanitize_html_fragment`. An
  allowlist change needs a test proving the dangerous input is stripped, not only that
  benign input survives.
- Sanitized HTML is safe only as the sanitizer wrote it. Change it afterwards only through
  `scraper`'s serializer or `lol_html`; hand-built HTML escapes every text node and
  attribute; never run a regex or string replace over it (`scraper` leaves `<`/`>`
  unescaped in attributes; `<style>` text must never form `</style>`).
- Parse a body as received only with `bounded_html`, never
  `Html::parse_document`/`parse_fragment`, in any crate: html5ever memory follows rebuilt
  formatting elements, not bytes (13 KB once built a million nodes). Work on the bounded
  tree; never parse the raw body a second time.
- A clipped parse ends the sanitized body with `CLIPPED_NOTICE`; `extract_reply_html`
  keeps clipped bodies whole.
- HTML-to-text is bounded on every axis (input bytes, nodes, table cells, indent) and
  converts the bounded tree's serialization; keep all limits (one message once ran the
  email workers out of memory).
- Walk parsed messages with loops, not recursion; reply stripping checks depth before it
  recurses.
- Keep the `reparent_children` override in `bounded_html`'s sink until ego-tree fixes
  child reparenting (plain scraper drops nodes).
- Enable `scraper`'s `deterministic` feature, or recomputed replyless HTML changes on
  every thread read.
- Reply cuts: Outlook starts the quote at `<hr>` + `div#divRplyFwdMsg`; "On ... wrote:"
  may share a text node with the reply, so cut at the text node and never return an
  empty reply.

Rules: `.agents/rules/rust/security.md`.
