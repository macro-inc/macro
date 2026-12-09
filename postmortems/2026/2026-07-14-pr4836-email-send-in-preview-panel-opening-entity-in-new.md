---
pr: 4836
title: "fix(soup): email send in preview panel opening entity in new split"
date: 2026-07-14
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/BaseInput.tsx"
  - "apps/web/src/features/block-email/component/EmailContext.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/lib/queries/email/draft.ts"
severity: user-facing
source: enriched
---

# fix(soup): email send in preview panel opening entity in new split

[#4836](https://github.com/macro-inc/macro/pull/4836), merged 2026-07-14.

## Symptom

Sending an email from a Soup preview could open the next item in a new split. Archive and mark-done could also move to the wrong item.

## Root cause

The mark-done flow could choose a navigation target after draft saving had already changed the Soup data, and it did not consistently preserve preview navigation.

## Fix

Capture the next entity ID before saving in `BaseInput.tsx` and pass it through `EmailContext.tsx` to the mark-done action. Suppress the intermediate Soup refetch and advance the preview itself when the flow started there.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4805](https://github.com/macro-inc/macro/pull/4805): Earlier fix to the post-mark-done focus target.
