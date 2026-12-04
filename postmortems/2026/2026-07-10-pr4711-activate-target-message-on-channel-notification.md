---
pr: 4711
title: "fix(inbox): activate target message on channel notification click"
date: 2026-07-10
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/PreviewPanel.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/utils.ts"
severity: user-facing
source: enriched
---

# fix(inbox): activate target message on channel notification click

[#4711](https://github.com/macro-inc/macro/pull/4711), merged 2026-07-10.

## Symptom

Clicking a channel notification in the new inbox opened the channel without highlighting the clicked message.

## Root cause

The preview navigation only targeted message and thread entities. A channel entity driven by a notification did not provide a target through that path.

## Fix

Resolve the message and thread from the channel entity or its notification in `next-soup/utils.ts`. Use `navigateChannelEntityToTarget` from `PreviewPanel.tsx` and `soup-view.tsx` to reactivate the target on each click.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
