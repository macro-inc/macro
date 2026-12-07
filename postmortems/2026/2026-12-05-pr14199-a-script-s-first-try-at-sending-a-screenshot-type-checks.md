---
pr: 14199
title: "fix(teammate): a script's first try at sending a screenshot type-checks"
date: 2026-12-05
area: "teammate"
crates:
  - "muppet"
  - "sdk"
  - "teammate"
paths:
  - "packages/muppet/utilities/scripts/index.ts"
  - "packages/muppet/utilities/scripts/test/scripts.test.ts"
  - "packages/muppet/utilities/scripts/test/agent/greeting.ts"
  - "packages/sdk/src/entities/images/image.ts"
  - "packages/sdk/src/entities/images/namespace.test.ts"
  - "packages/teammate/behavior/capabilities/later/index.ts"
  - "packages/teammate/behavior/prompt/charter/chips.md"
severity: user-facing
source: written
---

# fix(teammate): a script's first try at sending a screenshot type-checks

[#14199](https://github.com/macro-inc/macro/pull/14199).

## Symptom

On dev, a QA teammate was asked twice for a screenshot. Both times its first
`RunCapabilityScript` call failed with `tool_error`, and the retry worked. In
the spans, `agent.capability_script.check` reported `type_errors` with one
error each time, so the script never ran.

## Root cause

The model guessed two APIs wrong in the script that ends the task with the
picture:

- It compared `finishTask(...).delivery` with `'sent'` (TS2367).
  DescribeCapabilities printed the return type as written:
  `Promise<{ readonly delivery: Delivery['status'] }>`. `Delivery` is
  `z.infer<typeof Delivery>`, so its values never showed.
- It called `image.toMarkdown({ alt })`, but `StaticImage.toMarkdown` took
  only a string (TS2345).

## Fix

The signature renderer now expands a written type that picks a member of an
alias read off a value, as it already did for a type that says `typeof`
itself. A bare alias name such as a context stays as written. `toMarkdown`
takes its alt text as a string or `{ alt }`. The charter's picture example
shows alt text, and `finishTask`'s docs name "posted".

## How it was found

A QA pass (BUGS.md, "QA Teammate full pass"). The spans showed a warm checker
rejecting the script, which ruled out a cold start and the guest. The error
text exists only in the teammate's scrubbed transcript. It was read from a
single-use, read-only clone of the teammate's repository, minted as its owner.

## Prevention

A muppet test checks that a return type and a parameter picked from a
value-derived alias show their values. An SDK test checks both alt forms. The
general lesson: a value a script must match has to be visible in the docs the
model reads. An alias that is only meaningful after expansion counts as hidden.

## Prior art

- #12904: models guessed capability import paths, and the fix made the guessed
  paths resolve. Same failure mode, a guessed API.
- #12833: added the in-process script type check. It is why a wrong guess shows
  up as a failed first call instead of a runtime error.
- #13955 (`2026-12-04-pr13955-send-a-new-agent-s-hello-without-a-cold-type-check.md`):
  skips the check for one literal. This fix removes the error instead.
- #13542 (`2026-12-04-pr13542-let-a-teammate-read-the-images-people-send-it.md`):
  the same image SDK area. Test the SDK the way a script reaches it.
