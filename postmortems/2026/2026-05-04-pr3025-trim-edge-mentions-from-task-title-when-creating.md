---
pr: 3025
title: "fix(channel): trim edge @mentions from task title when creating from message"
date: 2026-05-04
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/core/util/taskExtraction.test.ts"
  - "js/app/packages/core/util/taskExtraction.ts"
severity: user-facing
source: enriched
---

# fix(channel): trim edge @mentions from task title when creating from message

[#3025](https://github.com/macro-inc/macro/pull/3025), merged 2026-05-04.

## Symptom

Tasks created from channel messages included mentions at the beginning or end of the generated title.

## Root cause

`Channel.tsx` converted the entire message to plain text before deriving the title.

## Fix

`Channel.tsx` strips leading and trailing user mention tags with `trimEdgeUserMentions` before converting to plain text. Interior mentions remain in the title, and assignment still reads mentions from the original message.

## How it was found

_not recorded_

## Prevention

`js/app/packages/core/util/taskExtraction.test.ts` covers repeated edge mentions, interior mentions, and text without edge mentions.

## Prior art

None found.
