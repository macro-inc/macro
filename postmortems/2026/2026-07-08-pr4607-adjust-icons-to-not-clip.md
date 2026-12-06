---
pr: 4607
title: "fix(icons): adjust icons to not clip"
date: 2026-07-08
area: "icons"
crates: []
paths:
  - "js/app/packages/icon/wide-book.svg"
  - "js/app/packages/icon/wide-calendar.svg"
  - "js/app/packages/icon/wide-channel.svg"
  - "js/app/packages/icon/wide-channel.tsx"
  - "js/app/packages/icon/wide-chat.svg"
  - "js/app/packages/icon/wide-chat.tsx"
  - "js/app/packages/icon/wide-company.svg"
  - "js/app/packages/icon/wide-company.tsx"
  - "js/app/packages/icon/wide-copy.svg"
  - "js/app/packages/icon/wide-csv.svg"
  - "js/app/packages/icon/wide-diagram.svg"
  - "js/app/packages/icon/wide-diagram.tsx"
  - "js/app/packages/icon/wide-docx.svg"
  - "js/app/packages/icon/wide-email.svg"
  - "js/app/packages/icon/wide-email.tsx"
  - "js/app/packages/icon/wide-file-code.svg"
  - "js/app/packages/icon/wide-file-image.svg"
  - "js/app/packages/icon/wide-file-md.svg"
  - "js/app/packages/icon/wide-inbox.svg"
  - "js/app/packages/icon/wide-inbox.tsx"
  - "js/app/packages/icon/wide-plus.svg"
  - "js/app/packages/icon/wide-plus.tsx"
  - "js/app/packages/icon/wide-search.svg"
  - "js/app/packages/icon/wide-share.svg"
  - "js/app/packages/icon/wide-task.svg"
  - "js/app/packages/icon/wide-task.tsx"
  - "js/app/packages/icon/wide-users.svg"
  - "js/app/packages/icon/wide-users.tsx"
severity: user-facing
source: enriched
---

# fix(icons): adjust icons to not clip

[#4607](https://github.com/macro-inc/macro/pull/4607), merged 2026-07-08.

## Symptom

Some wide icons clipped, and the inbox icon animation did not work in WebKit.

## Root cause

Several icon paths or transform origins extended too far into the available SVG bounds.

## Fix

The icon components under `js/app/packages/icon` adjust geometry to fit their viewboxes. The inbox animation is adjusted for WebKit.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
