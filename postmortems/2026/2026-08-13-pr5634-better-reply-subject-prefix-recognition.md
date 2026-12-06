---
pr: 5634
title: "fix(email): better reply subject prefix recognition"
date: 2026-08-13
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/util/subjectText.test.ts"
  - "apps/web/src/features/block-email/util/subjectText.ts"
severity: user-facing
source: enriched
---

# fix(email): better reply subject prefix recognition

[#5634](https://github.com/macro-inc/macro/pull/5634), merged 2026-08-13.

## Symptom

Reply subjects could get a second reply prefix or fail to get one when the prefix-like text appeared later in the subject.

## Root cause

`getSubjectText` looked for a case-sensitive `Re: ` substring instead of recognizing a prefix at the start.

## Fix

`subjectText.ts` recognizes a leading reply prefix case-insensitively. It prepends the standard prefix when none is present.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-email/util/subjectText.test.ts` covers mixed-case prefixes and prefix-like text inside the subject.

## Prior art

- [#5615](https://github.com/macro-inc/macro/pull/5615): linked by the PR as the issue this reply-prefix change resolves.
