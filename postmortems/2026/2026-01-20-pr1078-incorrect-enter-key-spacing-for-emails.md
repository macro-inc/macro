---
pr: 1078
title: "fix(email): incorrect enter key spacing for emails"
date: 2026-01-20
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/util/prepareEmailBody.ts"
severity: user-facing
source: enriched
---

# fix(email): incorrect enter key spacing for emails

[#1078](https://github.com/macro-inc/macro/pull/1078), merged 2026-01-20.

## Symptom

A line started with Enter in the email composer had paragraph spacing in the outgoing email.

## Root cause

`prepareEmailBody.ts` kept consecutive composer paragraphs as separate `p` elements in the exported HTML.

## Fix

`prepareEmailBody` calls `flattenConsecutiveParagraphs` on the parsed body. The helper groups adjacent paragraphs into a single `div`, moves their contents into it, and adds line breaks between nonempty paragraphs and their successors.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
