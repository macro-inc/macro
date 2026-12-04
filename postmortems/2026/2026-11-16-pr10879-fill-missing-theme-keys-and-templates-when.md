---
pr: 10879
title: "fix(auth): fill missing theme keys and templates when setting the sign-in message"
date: 2026-11-16
area: "auth"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/README.md"
  - "infra/stacks/fusionauth-instance/update-theme-message.ts"
severity: internal
source: enriched
---

# fix(auth): fill missing theme keys and templates when setting the sign-in message

[#10879](https://github.com/macro-inc/macro/pull/10879), merged 2026-11-16.

## Symptom

The sign-in theme-message update failed on themes copied before an identity-provider upgrade.

## Root cause

The provider rejected a theme save when the old theme lacked newly required message keys or templates.

## Fix

`update-theme-message.ts` copies missing required keys and templates from the built-in theme in the same patch as the message. The preview lists what would be added, and existing entries are preserved.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#9299](https://github.com/macro-inc/macro/pull/9299): Added the sign-in recovery message updater.
