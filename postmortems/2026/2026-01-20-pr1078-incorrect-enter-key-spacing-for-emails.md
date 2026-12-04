---
pr: 1078
title: "fix(email): incorrect enter key spacing for emails"
date: 2026-01-20
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/util/prepareEmailBody.ts"
severity: user-facing
source: backfilled
---

# fix(email): incorrect enter key spacing for emails

[#1078](https://github.com/macro-inc/macro/pull/1078), merged 2026-01-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes the issue with there being different spacing compared to Gmail and Superhuman when pressing enter in the input to create a new line. 

We introduce a `flattenConsecutiveParagraphs` function and call it within `prepareEmailBody` to remove consecutive paragraphs and replace with line breaks. This mimics the behavior of Gmail where consecutive text is just separated by a line break instead of a new node

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
