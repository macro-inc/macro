---
pr: 9288
title: "fix(email-compose): keep chips and typed text on Enter over an invalid address"
date: 2026-11-01
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/RecipientSelector.test.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): keep chips and typed text on Enter over an invalid address

[#9288](https://github.com/macro-inc/macro/pull/9288), merged 2026-11-01.

## Symptom

Pressing Enter or Tab on invalid recipient input could remove an existing To or Cc chip and clear typed text.

## Root cause

`RecipientSelector` appended the selected typed addresses to suggestions. With no matching result, Enter selected and toggled off a chip and the combobox cleared the input.

## Fix

Keep selected custom addresses in the hidden option set and stop appending them to suggestions. Invalid input can remain in the field without activating an existing chip.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/RecipientSelector.test.tsx` checks that invalid Enter preserves both recipient and typed text.

## Prior art

None found.
