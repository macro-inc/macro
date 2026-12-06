# Lexical Core

Shared Lexical nodes, Markdown transformers, and utilities for web editors,
static message rendering, and backend document conversion. Keep this package
independent of web components and browser-only imports; runtime-neutral libraries
such as `linkify-it` supply shared parsing behavior.

## Links

All Markdown import formats recognize bare URLs, common bare domains, email
addresses, and angle-bracket URLs with the shared matcher in
`utils/auto-link.ts`. URL matching runs during inline parsing so formatting
characters inside a URL remain literal. Code, existing links, mention payloads,
and escaped URL text retain their own syntax. Existing bare URLs become clickable
when imported; their source Markdown is not rewritten in storage.

An editor links a typed or pasted URL only once the caret leaves it, so a
message sent right after its URL holds the URL as plain text, and Lexical's
export escapes its `*`, `_`, `` ` `` and `~`. Import therefore links a URL whose
only escapes are of those characters; any other escape, such as `\.` or `\:`,
keeps it literal. `$convertToMarkdownString` also writes such a URL in unformatted text
without those escapes, so stored Markdown carries the URL as typed. Formatted
text keeps them, because a raw `*` or `~` would pair with the format's markers.

The editor and parser share URL validation and normalization. Preserve existing
percent escapes, use the HTTP/HTTPS/mailto allowlist, and continue past rejected
matches to find later valid links.

Internal Markdown persists an explicit removal as
`<m-link>{"url":"https://example.com","text":"https://example.com","title":"","unlinked":true,"format":0}</m-link>`.
The optional `unlinked` field imports as the existing `UnlinkedTextNode`; `format`
preserves its text formatting. Older clients ignore these fields and render a
normal link using the normalized URL. Removed labels that contain no URL export
as ordinary formatted text. A label with text color or highlight also carries
`styledText` with the label's formatted Markdown. Readers of the original
payload can still use `text`. External Markdown exports removed links as
escaped literal text.

Before this marker existed, removed links could be saved as plain URL text or as
ordinary link payloads. Their original intent cannot be recovered; legacy bare
URLs follow the automatic-linking policy.

Saved content can name any URL, so a link keeps a URL only when
`isAllowedLinkUrl` (`utils/link-url.ts`) accepts it: http, https, mailto, sms or
tel (the schemes Lexical's `LinkNode` opens), or a relative URL. It parses the
URL as a browser resolves an `href`, after Markdown unescaping. An `<m-link>` or
Markdown link to any other URL imports as its text alone; use
`STANDARD_TRANSFORMERS` from `transformers/customTransformers.ts`, never
Lexical's `TRANSFORMERS`, whose `LINK` does not check. PR and booking mentions
drop such a URL from saved JSON, and the web renderers check again before
rendering an anchor or opening a URL.

## Text formatting in Markdown

Internal Markdown stores text color as `<span data-color="red">text</span>`.
Highlights use `==text==` for yellow and add `data-highlight` to a span for
other colors, as in
`==<span data-color="red" data-highlight="blue">text</span>==`.
Unrecognized color tokens are discarded while the span's text is retained.
External Markdown writes highlights as `<mark data-highlight="true">text</mark>`
and drops colors. Every importer reads the attributed tag as a highlight.
External import also recognizes bare `<mark>` as a highlight. Internal and
combined import reserve the bare tag for comment marks.

A run of adjacent text nodes uses literal wrappers if any inline code in
the run has a color, highlight, or emphasis. Each code node uses
`<code data-md-code="true">…</code>`, with an outer color or highlight wrapper
when needed. Each ordinary text node uses a span with
`data-md-text="true"`, or a marked highlight tag with that attribute in
external Markdown. Internal wrappers record yellow explicitly as
`data-highlight="yellow"`. All wrappers carry their own emphasis as HTML
tags and punctuation and line separators as character references. Import
decodes each body once. Bare `<code>` tags remain document text in all
importers.

Links, tabs, and line breaks end a run. A line break after a literal run
uses `<br data-md-break="true">` to preserve any trailing backslash or spaces
in the decoded text. Runs without styled code use ordinary Markdown
formatting.

Center and right alignment are stored on the first line of a paragraph or
heading, as in `## Title <!-- md-align: right -->`. Alignment is read from the
trailing unescaped marker on a top-level paragraph or heading source line.
Generic comments such as `<!-- align: center -->` remain document text.
Markers in list items, quotes and table cells remain text. An alignment-like
comment typed as literal paragraph or heading text is escaped on export.
External export drops stored alignment.

## Canvas text

`canvas-text.ts` shares bounded Lexical JSON validation, plain-text seeds and
extraction between Canvas and its headless AI worker. Geometry, typography and
asset policy stay with Canvas.
