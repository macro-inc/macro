---
pr: 4841
title: "fix: create channel modal focus"
date: 2026-07-14
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/CreateChannelModal.tsx"
severity: user-facing
source: enriched
---

# fix: create channel modal focus

[#4841](https://github.com/macro-inc/macro/pull/4841), merged 2026-07-14.

## Symptom

Opening the Create Channel dialog did not reliably focus the channel name field.

## Root cause

In `CreateChannelModal.tsx`, the name input relied on its `autofocus` attribute while the dialog handled open focus.

## Fix

Store a ref to the input and focus it in the dialog's `onOpenAutoFocus` handler. Prevent the default focus action so it cannot override the explicit focus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
