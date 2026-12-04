---
pr: 5079
title: "fix(email): preserve paragraph spacing in sent emails"
date: 2026-07-22
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/util/flattenConsecutiveParagraphs.test.ts"
  - "apps/web/src/features/block-email/util/flattenConsecutiveParagraphs.ts"
  - "apps/web/src/features/block-email/util/prepareEmailBody.ts"
severity: user-facing
source: backfilled
---

# fix(email): preserve paragraph spacing in sent emails

[#5079](https://github.com/macro-inc/macro/pull/5079), merged 2026-07-22.

## Symptom

Bug report: paragraphs written in the email composer arrive with all their vertical spacing removed — the recipient (e.g. Gmail) sees every paragraph collapsed onto consecutive lines.

**Why:** the compose editor renders each `<p>` with a visible vertical gap (`my-4` in the markdown editor theme), so a single Enter looks like a paragraph break with a blank-line-sized gap. But before sending, `flattenConsecutiveParagraphs` (added in #1078, when the editor had no paragraph margins) rewrites runs of `<p>`s into a single `<div>` joined by **one** `<br>` each. On the wire that's just a line break, so the paragraph gap the sender sees never reaches the recipient. The theme change in #3645 made the editor spacing and the wire format disagree.

## Root cause

_not recorded_

## Fix

Join non-empty consecutive paragraphs with two `<br>`s so a paragraph break renders as a blank line, matching what the sender sees in the editor. Empty paragraphs (explicit blank lines, exported by Lexical as `<p><br></p>`) keep contributing their own `<br>` with no extra separator, so intentional blank lines still stack proportionally.

Also extracts `flattenConsecutiveParagraphs` from `prepareEmailBody.ts` into its own module (logic otherwise unchanged) so it can be unit-tested without pulling in the Lexical dependency graph, and adds tests covering paragraph joins, empty paragraphs, non-adjacent runs, media-only paragraphs, and inline markup.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/util/flattenConsecutiveParagraphs.test.ts`

## Prior art

_not recorded_
