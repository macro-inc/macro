---
pr: 14360
title: "fix(secret-masking): mask what masking again would find"
date: 2026-12-06
area: "secret-masking"
crates:
  - "secret_masking"
  - "teammate"
paths:
  - "crates/platform/auth/secret_masking/AGENTS.md"
  - "crates/platform/auth/secret_masking/fixtures.json"
  - "crates/platform/auth/secret_masking/proptest-regressions/test.txt"
  - "crates/platform/auth/secret_masking/src/lib.rs"
  - "crates/platform/auth/secret_masking/src/random.rs"
  - "crates/platform/auth/secret_masking/src/shapes.rs"
  - "crates/platform/auth/secret_masking/src/test.rs"
  - "packages/teammate/behavior/redaction/index.ts"
  - "packages/teammate/behavior/redaction/test/redaction.test.ts"
severity: internal
source: written
---

# fix(secret-masking): mask what masking again would find

[#14360](https://github.com/macro-inc/macro/pull/14360).

## Symptom

`test::masking_twice_masks_nothing_more` failed in a `Main Tests` run on a
Slack token prefix repeated in a URL's scheme (the "token in a scheme that runs
on from a mask's start" fixture): masking the masker's output again masked one
more secret. It failed about once in 200 local runs. A secret
the second pass finds was left in the text by the first.

## Root cause

Two gaps, in both the crate and the teammate's TypeScript copy:

- `shapes::scan` jumps to a shape's end once it matches, and a shape keeps its
  hint. A token inside that hint (a Slack token in a URL password's scheme, an
  access key in a private key's `BEGIN` label) was never looked at. Masked
  again, the outer shape's secret is a mask and the shape no longer matches,
  so the scan reaches the token.
- `random::mask_run` judges a run with `/` piece by piece, and the whole run as
  base64 only when no piece is masked. Once a piece is masked, the pieces
  before it, with their `/`, end at its mask: in the second pass they are a
  run of their own, which can read as base64.

## Fix

The shape scan now scans each masked shape's hint as the masked text would be
scanned, followed by the shape's mask, and masks the secrets found there. The
random masker judges the pieces before the first masked piece as one run, as
the second pass would. Both copies change together.

## How it was found

The property test failed in CI on an unrelated branch. Two property tests
built for the classes found 17,662 and 14,524 failures in 10 million inputs on
`main`.

## Prevention

`every_fixture_masks_as_written` now masks each fixture's output again and
fails if anything more is masked; the TypeScript fixture test does the same.
Fixtures for each gap, the CI case as a proptest regression, and two property
tests (`…_in_kept_hints`, `…_in_slashed_runs`) that fail on every run against
`main`. With the fix, 90 million seeded inputs over the three generators found
none.

## Prior art

- [#13595](https://github.com/macro-inc/macro/pull/13595): added the masker,
  its idempotence claim, and the property test that found both gaps; the claim
  covered scan positions after a mask but not text a mask leaves unscanned.
- [#13640](https://github.com/macro-inc/macro/pull/13640): added `find_shapes`
  for the fixture sanitizer, which now also reports secrets inside hints.
