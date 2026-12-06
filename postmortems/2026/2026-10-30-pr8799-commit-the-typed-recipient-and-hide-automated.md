---
pr: 8799
title: "fix(email-compose): commit the typed recipient and hide automated suggestions"
date: 2026-10-30
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/email-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/lib/core/component/RecipientSelector.ranking.test.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): commit the typed recipient and hide automated suggestions

[#8799](https://github.com/macro-inc/macro/pull/8799), merged 2026-10-30.

## Symptom

Pressing Enter on a full typed recipient address could select a different suggested address. Exact human names could also rank beneath weaker matches.

## Root cause

Fuzzy matches shared a score, so recency and length could promote a suggestion over the typed address. Same-domain ranking used the signed-in account instead of the sending inbox.

## Fix

Prioritize the typed address for commit and improve exact-name ranking in `RecipientSelector.tsx`. Use the active inbox for same-domain ranking and suppress automated suggestions.

## How it was found

The PR body records a case where Enter selected an address with a different local part.

## Prevention

Updated `RecipientSelector.ranking.test.tsx` and `email-composer.test.ts`.

## Prior art

None found.
