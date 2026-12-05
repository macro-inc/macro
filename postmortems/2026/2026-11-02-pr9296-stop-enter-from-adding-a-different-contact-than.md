---
pr: 9296
title: "fix(email-compose): stop Enter from adding a different contact than the address typed"
date: 2026-11-02
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/compose-recipient-input.tsx"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.ranking.test.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): stop Enter from adding a different contact than the address typed

[#9296](https://github.com/macro-inc/macro/pull/9296), merged 2026-11-02.

## Symptom

Pressing Enter after typing a complete email address could add a different address with a similar name. Chips showed only the name.

## Root cause

As contacts arrived and reordered, pointer-driven combobox selection could still win over the fully typed address.

## Fix

Prefer a valid typed address on Enter or Tab unless the keyboard explicitly moved the selection. Enable address display on compose and reply chips.

## How it was found

_not recorded_

## Prevention

`core/component/RecipientSelector.ranking.test.tsx` covers selection after contact results load and reorder for each inbox provider.

## Prior art

- [#8799](https://github.com/macro-inc/macro/pull/8799): Previously addressed committing typed recipients.
