---
pr: 1268
title: "fix(agents): translate the agents view's navigation, composer and picker labels"
date: 2026-12-12
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-interactions/primitives/create-interaction-controller.ts"
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/components/ConversationListControls.tsx"
  - "apps/web/src/features/agents-view/components/mobile-composer/send.tsx"
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/features/block-agent/primitives/create-tool-approval-controller.ts"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/agent-permissions-chat.ts"
  - "apps/web/src/lib/i18n/locales/en/agents-view.ts"
  - "rules/ast-grep-tests/__snapshots__/tsx-agents-view-labels-translated-snapshot.yml"
  - "rules/ast-grep-tests/tsx-agents-view-labels-translated-test.yml"
  - "rules/ast-grep/tsx-agents-view-labels-translated.yml"
  - "postmortems/2026/2026-12-12-pr1268-translate-the-agents-views-navigation-composer-and-picker-labels.md"
severity: user-facing
source: written
---

# fix(agents): translate the agents view's navigation, composer and picker labels

[#1268](https://github.com/macro-inc/macro-internal/pull/1268).

## Symptom

In a non-English interface language the Agents view still read in English:
the sidebar's navigation labels, section titles, search field, empty states
and create button, the conversation Group and Filter menus, the composer's
placeholder, Send and Stop buttons, the agent picker, and the toasts shown
when answering a tool approval or an agent's request failed. Screen readers
announced the English aria-labels too.

## Root cause

The view was translated piecemeal: a few labels went through `t()` while
the rest were string literals in JSX attributes, module constants and
controllers. The only lint, `tsx-menu-label-translated`, covers menu items,
not aria-labels, placeholders, tooltips or section titles.

## Fix

The strings render through `t()` from a new `agentsView` namespace (and two
`agentPermissionsChat` keys for tool-approval toasts). Filter and grouping
options keep their ids and give labels as getters so they follow language
changes. English text is unchanged.

## How it was found

Reading the Agents view against `.agents/rules/web/i18n.md` and grepping for
literal label attributes.

## Prevention

The ast-grep rule `tsx-agents-view-labels-translated` refuses literal
`aria-label`, `label`, `placeholder`, `tooltip`, `hint` and section labels in
the converted files; more Agents view files join its list as they are
translated.

## Prior art

Earlier "translate the ..." fixes (for example
`2026-12-04-pr13516-translate-the-month-s-n-more-link.md`) moved one surface
at a time to `t()`; the lesson repeats: a surface left half-translated keeps
regressing without a lint that covers its non-menu labels.
