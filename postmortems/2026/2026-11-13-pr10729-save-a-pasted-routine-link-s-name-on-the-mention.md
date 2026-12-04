---
pr: 10729
title: "fix(mentions): save a pasted routine link's name on the mention"
date: 2026-11-13
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/browser-test/draft.tsx"
  - "apps/web/src/features/channel/Input/browser-test/routine-paste.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/RoutineMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.tsx"
severity: user-facing
source: enriched
---

# fix(mentions): save a pasted routine link's name on the mention

[#10729](https://github.com/macro-inc/macro/pull/10729), merged 2026-11-13.

## Symptom

Pasted routine links showed their names in the composer but were stored without labels when sent.

## Root cause

`PreviewedRoutineMention` resolved a name for display without updating the stored mention node.

## Fix

Write a resolved name to the unnamed node in `DocumentMention.tsx`. Keep labels already chosen in the mention menu.

## How it was found

_not recorded_

## Prevention

Updated routine mention coverage in `RoutineMention.test.tsx` and added a composer browser case.

## Prior art

- [#10720](https://github.com/macro-inc/macro/pull/10720): Added resolved routine names for the display-only path.
