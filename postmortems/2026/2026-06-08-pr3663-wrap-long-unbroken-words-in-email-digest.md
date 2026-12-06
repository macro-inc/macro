---
pr: 3663
title: "fix: wrap long unbroken words in email digest"
date: 2026-06-08
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/email_formatting/templates/digest.html"
severity: user-facing
source: enriched
---

# fix: wrap long unbroken words in email digest

[#3663](https://github.com/macro-inc/macro/pull/3663), merged 2026-06-08.

## Symptom

Long unbroken URLs or IDs could overflow notification digest cells.

## Root cause

The body table in `email_formatting/templates/digest.html` used automatic sizing, so its width could expand to fit an unbreakable token.

## Fix

Add word-breaking rules to the title and body cells. Fix the body table layout so it honors the wrapper width and wraps long tokens, while keeping automatic column sizing in the title table.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
