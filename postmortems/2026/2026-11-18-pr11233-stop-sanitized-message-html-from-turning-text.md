---
pr: 11233
title: "fix(email): stop sanitized message HTML from turning text into markup"
date: 2026-11-18
area: "email"
crates:
  - "email_e2e"
  - "email_service"
  - "email_utils"
paths:
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/tests/sync_rendering.rs"
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/src/sanitizer.rs"
  - "crates/email_utils/src/sanitizer/test.rs"
  - "services/email_service/src/bin/reverse_sfs_mappings/process.rs"
  - "services/email_service/src/bin/reverse_sfs_mappings/process/test.rs"
  - "services/email_service/src/bin/reverse_sfs_mappings/reverse_sfs_mappings.rs"
  - "services/email_service/src/util/process_pre_insert/clean_message/remove_trailing_br_tags.rs"
  - "services/email_service/src/util/process_pre_insert/clean_message/remove_trailing_br_tags/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): stop sanitized message HTML from turning text into markup

[#11233](https://github.com/macro-inc/macro/pull/11233), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Sanitized message HTML could gain markup after it was sanitized, because two
steps change it afterwards and put text back together in a way that turns
text into tags:

- **Trailing-break cleanup (Gmail live sync and backfill).** It parsed the
  sanitized HTML and wrote it back by hand: text nodes as their decoded
  text, attribute values without escaping `"`. Text a sender escaped, such as
  `&lt;b&gt;` in a mail about HTML or an address in angle brackets, came back
  as a real tag in `body_html_sanitized` and `body_replyless`, so those words
  disappeared from the mail as Macro shows it. A quote inside an attribute
  value ended the value early.
- **Stylesheet scrubbing (every provider, signatures and composed bodies).**
  CSS comments and `@import` rules were deleted from `<style>` elements, which
  joins the text on either side. A stylesheet could be left holding
  `</style>`, which ends the element, and the rest of it was served as markup.

The same cleanup also recursed once per nested element, so a deeply nested
message could overflow the stack of the worker that ingests it, and the
`reverse_sfs_mappings` tool spliced a decoded URL into a `src` attribute
without escaping it.

## Fix

- `remove_trailing_br_tags`: detach the trailing nodes that show nothing
  (`<br>`s, whitespace, comments, emptied containers) from the parsed tree
  and write the result with the parser's serializer, walking with a loop
  instead of recursion. Trimming rules are unchanged. Text is now written with
  entities (`&nbsp;`, `&amp;`) where the old code wrote raw characters, so a
  Gmail message whose stored body differs only in that is rewritten once when
  it syncs again.
- `sanitizer.rs`: `</` in a scrubbed stylesheet is written `<\/` (the same to
  CSS), so whatever is left after removing text cannot close its element, and
  a removed `@import` leaves a space so two partial imports cannot join.
  Comments are still deleted outright, since in a selector a comment separates
  nothing (`div/**/.x` is `div.x`).
- `reverse_sfs_mappings`: escape the restored URL for the attribute.
- `crates/email_utils/AGENTS.md`: how code that edits sanitized HTML must
  write it back.
- Unit tests for each, and end-to-end scenarios in
  `crates/email_e2e/tests/sync_rendering.rs` on both providers
  (`*_escaped_markup_stays_text`, `*_sanitized_html_keeps_its_shape`), with
  their rows in `coverage/checks.tsv` and `coverage/proofs.tsv`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/sync_rendering.rs`

## Prior art

_not recorded_
