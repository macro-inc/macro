---
pr: 5079
title: "fix(email): preserve paragraph spacing in sent emails"
date: 2026-07-22
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/util/flattenConsecutiveParagraphs.test.ts"
  - "apps/web/src/features/block-email/util/flattenConsecutiveParagraphs.ts"
  - "apps/web/src/features/block-email/util/prepareEmailBody.ts"
severity: user-facing
source: enriched
---

# fix(email): preserve paragraph spacing in sent emails

[#5079](https://github.com/macro-inc/macro/pull/5079), merged 2026-07-22.

## Symptom

Email recipients saw consecutive paragraphs without the vertical gaps visible in the composer.

## Root cause

`flattenConsecutiveParagraphs` joined exported paragraphs with one line break, while the editor theme displayed paragraph margins.

## Fix

Extract `flattenConsecutiveParagraphs` from `prepareEmailBody.ts` and use two breaks between non-empty paragraphs. Explicit empty paragraphs keep their own break without another separator.

## How it was found

A bug report described paragraphs arriving on consecutive lines.

## Prevention

Added paragraph spacing, explicit blank line, separate run, media, and markup cases in `flattenConsecutiveParagraphs.test.ts`.

## Prior art

- [#1078](https://github.com/macro-inc/macro/pull/1078): Introduced paragraph flattening for the outbound body.
- [#3645](https://github.com/macro-inc/macro/pull/3645): Changed the editor paragraph spacing that the outbound body needed to match.
