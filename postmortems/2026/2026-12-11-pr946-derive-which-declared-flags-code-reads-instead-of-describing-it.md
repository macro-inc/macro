---
pr: 946
title: "fix(flags): derive which declared flags code reads instead of describing it"
date: 2026-12-11
area: "flags"
crates:
  - "checks"
  - "web"
paths:
  - "feature-flags.json"
  - "checks/checks/python/feature_flag_readers.py"
  - "checks/tests/test_feature_flag_readers.py"
  - "apps/web/src/observability/browser.ts"
  - "apps/web/src/lib/feature-flags/declared.ts"
  - ".agents/rules/feature-flags.md"
  - ".agents/skills/feature-flags/SKILL.md"
  - "checks/AGENTS.md"
severity: internal
source: written
---

# fix(flags): derive which declared flags code reads instead of describing it

[#946](https://github.com/macro-inc/macro-internal/pull/946).

## Symptom

`feature-flags.json` said which flags code reads, and 24 of those claims were
wrong: 19 flags described as "Declared from PostHog; not read by code" were
read, four described live features whose readers were gone, and one claimed a
web reader that doesn't exist.

## Root cause

The flagPig port (#457) wrote the descriptions from an older flag list rather
than from main's code, so flags main already read (for example
`enable-pptx-create`, `disable-memory-refresh`) were marked unread. Flags whose
readers #643 and earlier changes removed kept descriptions of a live feature.
Nothing compared the hand-written claims with the code.

## Fix

Descriptions now say only what a flag controls. `feature_flag_readers.py`
derives readers from the code (Rust `feature_flags_core::flags::<KEY>`, web
`key: '<key>'` or a `FlagKey`-typed literal, outside tests). `enable-browser-otel`
was read through an untyped string, so it is now `FlagKey`-typed.

## How it was found

Code reading: diffing every declared key against the flag reads in code.

## Prevention

`feature_flag_readers.py` fails when a declared key has no reader and is not on
its shrinking `UNREAD` list, when a listed key gains a reader, and when a
description claims whether code reads the flag.

## Prior art

None found.
