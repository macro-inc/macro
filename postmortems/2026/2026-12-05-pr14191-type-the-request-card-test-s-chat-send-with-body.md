---
pr: 14191
title: "fix(teammate): type the request card test's chat send with Body"
date: 2026-12-05
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/secrets/test/requests.test.ts"
severity: ci
source: written
---

# fix(teammate): type the request card test's chat send with Body

[#14191](https://github.com/macro-inc/macro/pull/14191), merged _not yet_.

## Symptom

After two PRs merged six seconds apart, `packages/teammate` stopped type
checking on main: `secrets/test/requests.test.ts` lines 100–169 failed with
TS2345, "not assignable to parameter of type `Following`". Every web-app PR's
CI failed until it was fixed.

## Root cause

#13408 widened the chat port's `send` (and `dm`, `reply`) from `text: string`
to `text: Body` (`string | RichMessage`). #13482 added a test whose fake chat
declared `send(channelId: string, text: string)`. A function taking only
`string` can't stand in for one that must accept `Body`, so the fake context
no longer satisfied `Following`. Each PR passed CI against a main that didn't
yet have the other; nothing reran the type check on the combination before
both merged.

## Fix

The fake `send` takes `text: Body` and records `textOf(text)`, like the other
chat fakes #13408 updated.

## How it was found

The merge sweeper saw main's `packages/teammate` type check fail after both
merges.

## Prevention

The type check in PR CI catches this once a PR is tested against a main that
has both changes; no new check, since the gap is two PRs passing CI on bases
that each lacked the other, which only a merge queue that tests the combined
result would close.

## Prior art

None found.
