---
pr: 11590
title: "fix(email): bound sanitizing and reply stripping of huge email bodies"
date: 2026-11-20
area: "email"
crates:
  - "email_utils"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/Cargo.toml"
  - "crates/email_utils/src/body_replyless/html_parser.rs"
  - "crates/email_utils/src/body_replyless/test.rs"
  - "crates/email_utils/src/bounded_html.rs"
  - "crates/email_utils/src/bounded_html/test.rs"
  - "crates/email_utils/src/lib.rs"
  - "crates/email_utils/src/sanitizer.rs"
  - "crates/email_utils/src/sanitizer/test.rs"
  - "crates/email_utils/tests/text_conversion_memory.rs"
severity: user-facing
source: backfilled
---

# fix(email): bound sanitizing and reply stripping of huge email bodies

[#11590](https://github.com/macro-inc/macro/pull/11590), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The email sync workers sanitize every HTML body (`sanitize_email_html`) and strip its quoted history (`compute_body_replyless`), and both parsed the whole body with html5ever. This is the same class of failure as the plain-text conversion just fixed (#11546), where one oversized message ran the workers out of memory.

html5ever's cost follows what it builds, not the bytes it reads:
- It rebuilds every still-active formatting element (`<b>`, `<font>`…) inside each new paragraph, attributes included. 13 KB of HTML (a paragraph opening 1,000 distinct `<b id=…>`, then 1,000 `<p>x`) builds a million nodes, and sanitizing it took 524 MB and 23 s.
- Rebuilt elements share their attribute values in the tree, but a serialization writes each copy out. 214 KB (five `<b>` with a 4,000-character title, rebuilt over 50,000 paragraphs) took 3.3 GB to sanitize and stored a 700 MB body.
- Most tags scan its stack of open elements, and each new formatting element is compared with every open one of the same name, cloning and sorting both attribute lists. So deep nesting costs time squared: 40,000 nested `<div>` plus 40,000 `</p>` (351 KB) took 43 s.
- Reply stripping recurses once per nesting level, so a body nested 10,000 elements deep overflows the stack, which aborts the whole worker process.

A byte or tag count bounds none of these. A first version of this PR capped `<` tags, and review showed the 13 KB case passes any such cap.

## Fix

```
body ──► bounded_html: feed one tag at a time into scraper's tree, through a sink that
         counts what each change adds; the first change past a limit stops the feed,
         and every later change is refused ──► (tree, clipped)
sanitize:  clean what was parsed ──► clipped? append the notice
replyless: clipped? ──► return the body whole
           else      ──► find the reply as before
```

The limits, one commit each, each with its measured case:

| Limit | Value | Bounds |
|---|---|---|
| `MAX_HTML_NODES` | 250,000 | Nodes built: elements (a template's contents node too), comments, and a text node only when it is new (the tokenizer splits text at every line break). Every four attributes count a node, counted across elements, since every rebuilt element copies them. |
| `MAX_HTML_TEXT_BYTES` | 16 MiB | Text, attribute names and values, and comments as a serialization writes them: each rebuilt element's attributes again, and escapes (`&amp;`, `&quot;`) at their written length, except in the raw-text elements (`<style>`, `<script>`…) that are written unescaped. This bounds the serialization ammonia parses and the body stored. |
| `MAX_ELEMENT_ATTRIBUTES` | 1,000 | One element's attributes. Serialized they are one tag, which html5ever checks pairwise, and a repeated `<body>` merges the names it lacks into the one body element. |
| `MAX_FORMATTING_DEPTH` | 32 | Formatting elements nested inside one another within the nearest table cell, counting at most three copies of an identical tag, as html5ever's list does. This bounds the pairwise comparisons in this parse and in ammonia's, without clipping old mail that opens a `<font>` per line and never closes it. 64 was measured too: the worst case found, 1,000-attribute tags closed and reopened under 63 open ones (9.5 MB), took 24 s against 13 s at 32. |
| `MAX_HTML_DEPTH` | 512 | Nesting overall, which bounds the stack scans and reply stripping's recursion. |

`bounded_html` wraps scraper's own `TreeSink`, so below every limit the parse builds the same tree as `Html::parse_document` did. It keeps no parse errors: scraper stored every one, and 5 MB of NUL bytes, each an error that builds nothing, peaked at 609 MB. Feeding one tag at a time stops the parse within a tag of a limit instead of reading the rest. Returning the body whole is reply stripping's existing answer for a body with no reply separator.

The sanitizer can't skip a body: what it returns is the only HTML the reader shows, so it clips, like webmail clients that cut off very long messages. The app has no existing marker for a truncated body (no GraphQL field or reader banner), so a clipped body ends with a plain paragraph: "This message is too long to show in full. Download it as .eml to read the original." The thread's "Download .eml" action already fetches the provider's original message. **The notice text is not localized**: it is stored in the body, which has no locale.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_utils/tests/text_conversion_memory.rs`

## Prior art

_not recorded_
