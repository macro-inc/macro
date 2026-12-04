---
pr: 535
title: "fix: support message tag for empty message"
date: 2025-12-10
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix: support message tag for empty message

[#535](https://github.com/macro-inc/macro/pull/535), merged 2025-12-10.

## Symptom

A message notification with empty-string content lost its message tag, while one with a
newline kept the tag.

## Root cause

`EntityWithEverything` required `messageContent` to be truthy when classifying
notification metadata.

## Fix

`js/app/packages/macro-entity/src/components/EntityWithEverything.tsx` now classifies
the notification as a message whenever its metadata has the `messageContent` field. An
empty string therefore produces the same tag as other message content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
