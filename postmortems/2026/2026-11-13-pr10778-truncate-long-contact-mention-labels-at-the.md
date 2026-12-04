---
pr: 10778
title: "fix(channels): truncate long contact mention labels at the message width"
date: 2026-11-13
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ContactMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.tsx"
severity: user-facing
source: enriched
---

# fix(channels): truncate long contact mention labels at the message width

[#10778](https://github.com/macro-inc/macro/pull/10778), merged 2026-11-13.

## Symptom

A long contact mention could widen a channel message and make the view scroll sideways.

## Root cause

The contact mention was an atomic `inline-flex` box with no width cap, so message text wrapping did not constrain the label.

## Fix

`ContactMention.tsx` caps the chip to the line width, truncates its label, and keeps its icon fixed in size. The hover card wraps the full name and address.

## How it was found

A 390 px phone layout showed the message extending 220 px past its row.

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.browser.e2e.ts` checks desktop, narrow split, and phone layouts.

## Prior art

None found.
