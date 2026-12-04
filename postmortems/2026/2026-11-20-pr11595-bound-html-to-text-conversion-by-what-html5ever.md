---
pr: 11595
title: "fix(email): bound HTML-to-text conversion by what html5ever builds"
date: 2026-11-20
area: "email"
crates:
  - "email_utils"
paths:
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/src/body_parsed.rs"
  - "crates/email_utils/src/body_parsed/test.rs"
  - "crates/email_utils/src/bounded_html.rs"
  - "crates/email_utils/src/bounded_html/test.rs"
  - "crates/email_utils/src/sanitizer/test.rs"
  - "crates/email_utils/tests/text_conversion_memory.rs"
severity: user-facing
source: backfilled
---

# fix(email): bound HTML-to-text conversion by what html5ever builds

[#11595](https://github.com/macro-inc/macro/pull/11595), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

#11546 bounded the HTML-to-text conversion in `email_utils::body_parsed` by input size (512 KiB), table cells and prefix width. That's not enough on its own: html2text builds its tree with html5ever, which rebuilds every still-active formatting element (`<b>`, `<font>`…) inside each new paragraph. So 13 KB of HTML (a paragraph opening 1,000 distinct `<b id=…>`, then 1,000 `<p>x`) builds about a million nodes, and `html_to_plaintext` peaked at 2.5 GB. Parse time is also quadratic under deep nesting: 40,000 nested `<div>` closed by 40,000 `</p>` took 28 s.

Email converts only sanitized HTML, which #11590's bounded parse now limits. But calendar event descriptions reach `html_to_plaintext` as the provider sent them (`calendar_events/src/domain/ics.rs`), so one crafted invite could run the calendar service out of memory.

## Fix

```
html ──► first 512 KiB (as before)
     ──► bounded_html::parse_document_for_text(html, 64,000 nodes), scripting off: clipped? ──► None, logged once
     ──► serialize that tree ──► html2text parses the serialization, never the body
     ──► table and prefix limits, render (as before)
```

Checking the body with the bounded parse and then handing html2text the body is not enough. The bounded parse uses html5ever 0.26, as scraper does, while html2text uses 0.38 with scripting off, and the two build different trees from some markup. Wrapped in `<noscript>` (scripting on, the check sees its contents as text) or `<select>` (0.38 parses tags inside it, 0.26 drops them), the 13 KB body passed such a check and still took html2text 2.5 GB. So the conversion parses with scripting off, as html2text does, and html2text converts the bounded tree's well-formed serialization, which it re-parses into the same tree. That's the pattern the sanitizer already uses with ammonia. Two details keep the re-parse faithful:
- **Quirks mode.** Scraper writes any doctype as `<!DOCTYPE html>`, so a legacy doctype, common in Outlook mail, would be re-read in no-quirks mode. There a paragraph before a table closes and the formatting around it is rebuilt: different emphasis marks, and twice the memory for crafted HTML (203 MB against main's 98 MB). The serialization keeps the tree's mode: no doctype for quirks mode, and a limited-quirks doctype for limited quirks.
- **Moved nodes.** Scraper's tree sink moves children with ego-tree's `reparent_from_id_append`, which (in ego-tree 0.6.3) gives only the first and last moved child its new parent, so a later move of any other one dropped it from the tree. `<b><div>a<p><div>lost</b>` lost "lost". html2text's own tree kept it, so reading scraper's tree would have lost words from calendar descriptions. The bounded sink now moves children one at a time.

The conversion gets its own node limit, 64,000, below the sanitizer's 250,000. html2text's tree and render take 1.3 to 1.9 KB a node, so a body inside the sanitizer's limit could still take 457 MB (`<p><b><b><b>` and 49,000 `<p>x`). At 64,000, a conversion stays near 120 MB. Real mail within 512 KiB builds far fewer nodes: a 512 KiB newsletter builds about 17,000.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_utils/tests/text_conversion_memory.rs`

## Prior art

_not recorded_
