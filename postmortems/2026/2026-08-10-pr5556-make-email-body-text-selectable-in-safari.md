---
pr: 5556
title: "fix(email): make email body text selectable in Safari"
date: 2026-08-10
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/EmailMessageBody.tsx"
severity: user-facing
source: enriched
---

# fix(email): make email body text selectable in Safari

[#5556](https://github.com/macro-inc/macro/pull/5556), merged 2026-08-10.

## Symptom

Email body text could not be selected in Safari.

## Root cause

The app's selection override could not reach the email message rendered in a shadow root, leaving the global WebKit selection restriction in effect.

## Fix

Set `-webkit-user-select: text` on the message div inside the shadow root in `EmailMessageBody.tsx`. Descendants can inherit the selection behavior there.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
