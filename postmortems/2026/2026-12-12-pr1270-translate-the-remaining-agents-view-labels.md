---
pr: 1270
title: "fix(agents): translate the remaining agents view labels"
date: 2026-12-12
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentPickerIdentity.tsx"
  - "apps/web/src/features/agents-view/components/AgentSessionCodeDetails.tsx"
  - "apps/web/src/features/agents-view/components/AgentSessionListSkeleton.tsx"
  - "apps/web/src/features/agents-view/components/AgentSessionRow.tsx"
  - "apps/web/src/features/agents-view/components/ModelSelector.tsx"
  - "apps/web/src/features/agents-view/components/agents-page-skeleton.tsx"
  - "apps/web/src/features/agents-view/mobile-agent-composer.tsx"
  - "apps/web/src/features/agents-view/views/AgentSessionListItem.tsx"
  - "apps/web/src/features/agents-view/views/MobileAgentPicker.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/agents-view/views/RepositoryPicker.tsx"
  - "apps/web/src/lib/i18n/locales/en/agents-view.ts"
  - "rules/ast-grep-tests/__snapshots__/tsx-agents-view-labels-translated-snapshot.yml"
  - "rules/ast-grep-tests/tsx-agents-view-labels-translated-test.yml"
  - "rules/ast-grep/tsx-agents-view-labels-translated.yml"
  - "postmortems/2026/2026-12-12-pr1270-translate-the-remaining-agents-view-labels.md"
severity: user-facing
source: written
---

# fix(agents): translate the remaining agents view labels

[#1270](https://github.com/macro-inc/macro-internal/pull/1270).

## Symptom

After #1268, a non-English interface language still showed English in the
Agents view's repository and branch pickers (labels, search placeholders,
empty and error states, Retry), the phone agent picker (titles, back
buttons, "Use default", search labels), the new conversation page's mode
switch and coding placeholder, loading skeletons, list row status dots and
the pull request link's aria-label.

## Root cause

#1268 scoped `tsx-agents-view-labels-translated` to the six files it
converted, so the rest of the feature had no lint and kept its literals.

## Fix

Those strings render through `t()` in the `agentsView` namespace (reusing
`agentControls` keys that already existed). The phone picker's "is there a
Suggested section" check read the section's English label; it now reads a
`suggested` flag so translation doesn't break it. The rule now covers every
`.tsx` under `features/agents-view` (tests ignored) and skips string
operands of `===`/`!==` comparisons, which are ids, not labels.

## How it was found

Widening the rule's `files` to the whole feature and running `ast-grep scan`.

## Prevention

The rule covers the whole Agents view, so a new literal label anywhere in it
fails CI.

## Prior art

`2026-12-12-pr1268-translate-the-agents-views-navigation-composer-and-picker-labels.md`
converted the first six files and noted that the rest would join the rule's
list as they were translated; a feature-wide scope avoids that list going
stale.
