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
source: backfilled
---

# fix(email-compose): commit the typed recipient and hide automated suggestions

[#8799](https://github.com/macro-inc/macro/pull/8799), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Depends on #8798 and includes its commits until it merges.

Typing `sam@example.com` in To and pressing Enter committed `sam+123456@example.com`. Fuzzy search gives every hit the same score, so recency and length chose the first suggestion, and the typed address was appended after every match. Mail could go to someone other than the person typed.

Typing `gab` left a contact named Gab Lee, on an `onmicrosoft.com` address, out of the top suggestions, below recent people whose names only contain "gab". The same-domain boost also followed the Macro login, so an Outlook inbox on another domain favored the login's colleagues.

After Send refused an empty To, adding a recipient left "Please select at least one recipient" on screen until the next Send. Missing message and subject errors behaved the same.

Recipient suggestions offered notification, bounce and no-reply mailboxes next to people.

## Fix

Search keeps freshSort's order, then sorts by match strength, stable within each group. The typed address is ranked with the results.

```
               query "sam@example.com"     query "gab"
address        the typed address           (none)
address-start  the typed address + ".au"   (needs "@")
word-start     sam+123456@example.com      Gabriel Ortiz, Gab Lee
other          ...                         Ana Ngabo, Vagabond Coffee
```

Send checks a table of requirements and remembers the first one the draft misses. Its error shows only while that requirement is still unmet.

```
Send -> first unmet { error, met } -> refused
validationError(type) -> refused.error while refused.type == type and !refused.met()
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/email-composer.test.ts`
- `apps/web/src/lib/core/component/RecipientSelector.ranking.test.tsx`

## Prior art

_not recorded_
