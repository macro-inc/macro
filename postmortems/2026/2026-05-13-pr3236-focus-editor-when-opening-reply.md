---
pr: 3236
title: "fix(email): focus editor when opening reply"
date: 2026-05-13
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): focus editor when opening reply

[#3236](https://github.com/macro-inc/macro/pull/3236), merged 2026-05-13.

## Symptom

After clicking Reply or Reply All, users had to click inside the email body before typing.

## Root cause

`BaseInput.tsx` could consume `shouldFocusInput` before the newly mounted editor was captured, leaving the focus call with no target.

## Fix

Handle Reply and Reply All in the reply-type callback and schedule focus after mount. Keep the existing desktop focus request pending until the editor is defined.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
