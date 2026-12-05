---
pr: 6952
title: "fix(comments): stop starting a comment from remounting the document"
date: 2026-09-24
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/channel/use-channel-participants.test.tsx"
  - "apps/web/src/features/channel/use-channel-participants.ts"
severity: user-facing
source: enriched
---

# fix(comments): stop starting a comment from remounting the document

[#6952](https://github.com/macro-inc/macro/pull/6952), merged 2026-09-24.

## Symptom

Starting a document comment could jump the view to the top and freeze Safari on a document with long unbroken text.

## Root cause

`useChannelParticipants` read `data` from a disabled pending query, suspending and remounting the notebook. WebKit also sized the notebook's flex item from the unbroken text.

## Fix

`use-channel-participants.ts` gates the read with `queryReadyGate` so a document composer does not suspend. `Notebook.tsx` uses a zero flex basis to avoid content-based sizing.

## How it was found

A recording of the issue showed the page jump before the composer appeared.

## Prevention

`use-channel-participants.test.tsx` covers rendering without a channel and loading real participants without suspension. `apps/web/AGENTS.md` updates the query-read rule.

## Prior art

None found.
