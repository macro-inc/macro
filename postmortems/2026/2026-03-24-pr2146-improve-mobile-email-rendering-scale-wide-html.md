---
pr: 2146
title: "fix(email): improve mobile email rendering \u2014 scale wide HTML, tighten spacing"
date: 2026-03-24
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
  - "js/app/packages/block-email/component/TopBar.tsx"
severity: user-facing
source: enriched
---

# fix(email): improve mobile email rendering — scale wide HTML, tighten spacing

[#2146](https://github.com/macro-inc/macro/pull/2146), merged 2026-03-24.

## Symptom

Wide HTML emails overflowed or clipped on mobile.

## Root cause

In `EmailMessageBody.tsx`, the rendered message body used overflow scrolling without scaling to the available width.

## Fix

Measure the expanded message body against its host and set CSS `zoom` when the content is wider. Reapply the sizing after host resizing and image loads. Tighten subject and header spacing and omit the redundant mobile top-bar subject.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
