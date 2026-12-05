---
pr: 10732
title: "fix(forms): show a poll card's loading and stalled states"
date: 2026-11-14
area: "forms"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-form/definition.ts"
  - "apps/web/src/features/block-form/form-block-loading.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.tsx"
severity: user-facing
source: enriched
---

# fix(forms): show a poll card's loading and stalled states

[#10732](https://github.com/macro-inc/macro/pull/10732), merged 2026-11-14.

## Symptom

A poll card in a channel showed a header above an empty body without options or a loading indicator.

## Root cause

_not recorded_

## Fix

A nested form uses `FormBlockLoading` to show a skeleton immediately. After ten seconds it shows a stalled state with Reload and reports a diagnostic event.

## How it was found

A channel poll card was observed in this state while its data reads returned normally for other viewers.

## Prevention

`LexicalMarkdown/component/decorator/browser-test/poll-card.browser.e2e.ts` covers the suspended card's loading and stalled states.

## Prior art

None found.
