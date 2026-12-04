---
pr: 4286
title: "fix(email): clean up reply draft when the body is emptied"
date: 2026-06-23
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
  - "js/app/packages/block-email/util/prepareEmailBody.ts"
  - "js/app/packages/queries/email/draft.ts"
severity: user-facing
source: backfilled
---

# fix(email): clean up reply draft when the body is emptied

[#4286](https://github.com/macro-inc/macro/pull/4286), merged 2026-06-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Emptying a reply's body left an empty draft behind because `hasDraftContent` counted the auto-derived reply recipients as content, so `collectDraft` never returned null and the draft was re-saved instead of deleted. The reply path now omits recipients from the content check (compose still counts user-entered recipients), so clearing a reply deletes its draft. Verified in-app: typing creates a draft, clearing the body removes it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
