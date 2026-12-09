---
pr: 6887
title: "fix(md): parse text paste for new agent mentions"
date: 2026-09-24
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(md): parse text paste for new agent mentions

[#6887](https://github.com/macro-inc/macro/pull/6887), merged 2026-09-24.

## Symptom

Pasting a current agent-session URL into a markdown editor could leave an ordinary link
where an agent mention was expected.

## Root cause

`parseMacroAppUrl` validated the route segment directly against block names, so the
plural agents route did not match the agent alias.

## Fix

`textPastePlugin.ts` maps the plural route to the singular block alias before
validation. Both current and legacy URLs can resolve to agent mentions.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin.test.ts`
checks both route spellings and retention of the message parameter while dropping the
referral parameter.

## Prior art

None found.
