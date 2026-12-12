---
pr: 1290
title: "fix(settings): translate the Integrations page's dialogs, toasts and status words"
date: 2026-12-12
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/connections/add-custom-mcp-dialog.tsx"
  - "apps/web/src/features/settings/connections/ai-provider.tsx"
  - "apps/web/src/features/settings/connections/catalog-rows.tsx"
  - "apps/web/src/features/settings/connections/connection-source.tsx"
  - "apps/web/src/features/settings/connections/disconnect-confirm.tsx"
  - "apps/web/src/features/settings/connections/integration-items.tsx"
  - "apps/web/src/features/settings/connections/integrations-list.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.tsx"
  - "apps/web/src/features/settings/connections/leftover-row.tsx"
  - "apps/web/src/features/settings/connections/slack-channel-import/SlackChannelImportCard.tsx"
  - "apps/web/src/lib/i18n/locales/en/settings-integrations.ts"
  - "rules/ast-grep/tsx-settings-integrations-toasts-translated.yml"
  - "rules/ast-grep-tests/tsx-settings-integrations-toasts-translated-test.yml"
  - "rules/ast-grep-tests/__snapshots__/tsx-settings-integrations-toasts-translated-snapshot.yml"
  - "postmortems/2026/2026-12-12-pr1290-translate-the-integrations-pages-dialogs-toasts-and-status-words.md"
severity: user-facing
source: written
---

# fix(settings): translate the Integrations page's dialogs, toasts and status words

[#1290](https://github.com/macro-inc/macro-internal/pull/1290).

## Symptom

In a non-English interface language Settings → Integrations read in two
languages: the previous-apps card, notices and outage banner were
translated, while the disconnect and remove dialogs, every failure and
success toast, status words such as "Needs reconnecting" and "Reconnect
required", the kind-chip tooltips, the "Third party" provider and the email,
GitHub, Granola, MCP and coding-agent row text stayed English.

## Root cause

The page was translated piecemeal: new notices went through `t()` while
older strings stayed literals, some built by concatenation
(`` `Disconnect ${title}?` ``). Nothing checked the folder for literal
toasts or dialog text.

## Fix

The strings come from the `settingsIntegrations` namespace with
`{{name}}`/`{{app}}` placeholders and a plural message for the account
count. Module-level text (kind-chip tooltips, email connect labels) is read
through getters or functions so it follows language changes. MCP and API
chip labels stay as they are.

## How it was found

Reading the folder against `.agents/rules/web/i18n.md` and grepping for
literals beside `t('settingsIntegrations.…')`.

## Prevention

The ast-grep rule `tsx-settings-integrations-toasts-translated` refuses a
toast in `features/settings/connections` whose text is a string or
template literal outside `t()`; on `leftover-row.tsx` as it was, it reports
five violations.

## Prior art

`2026-12-12-pr1268-translate-the-agents-views-navigation-composer-and-picker-labels.md`
fixed the same half-translated state on the Agents view and added a lint
for its labels; the lesson repeats: a surface translated piecemeal keeps
regressing until a rule covers the text it left behind.
