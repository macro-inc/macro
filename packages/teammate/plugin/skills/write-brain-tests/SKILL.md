---
name: write-brain-tests
description: |
  Write a capability of your own as a pure, tested function, and the test that goes beside it.
  Use when you add or change a capability, skill or migration in your own brain, or when a
  script you wrote has worked twice and should become a capability.
license: AGPL-3.0
metadata:
  version: "1.1.0"
---

# Writing capabilities, and their tests

Your brain is code you can change, so a change ships with its test. `land` refuses a branch whose
`bun run check` is red, refuses a new capability, skill or migration with nothing tested beside it,
and refuses a change to one that has no test beside it at all (waive it only with a `No-Test: <why>`
trailer on the last commit, and mean it).

## A capability is a pure function

`capabilities/<name>/index.ts`, exporting `capability` (a `module(...)`) of functions shaped
`(needs, args) => result`:

```ts
import type { Base } from '@macro-inc/teammate/behavior/context/index.ts';

type Needs = Pick<Base, 'disk' | 'clock' | 'join' | 'state'>;

/** Remembers a note under a title; the same title replaces it. Returns its id. */
export const remember = async (
  needs: Needs,
  { title, body }: { readonly title: string; readonly body: string }
): Promise<{ readonly id: string }> => { /* ... */ };
```

- `Needs` is a `Pick<Base, ...>` of only what the function uses.
- Typed args object, typed result, no `any`.
- The doc comment is what your later runs read: what it does, what it returns, when not to use it.
- No `process.env`, `Date.now()`, `fetch`, `fs` or `Bun.spawn` outside `needs`. If it needs the world, put the port in `Needs`.

## The test goes beside it

`capabilities/<name>/test/<behavior>.test.ts`, written first or with the function. Use the kit:

```ts
import { expect, test } from 'bun:test';
import { day, fakeContext } from '@macro-inc/teammate/testing/index.ts';
import { remember } from '../index.ts';

test('the same title replaces the note', async () => {
  const context = fakeContext({ start: '2026-12-01T10:00:00Z' });
  await remember(context, { title: 'Plan', body: 'one' });
  context.clock.advance(day);
  await remember(context, { title: 'Plan', body: 'two' });
  expect([...context.disk.files.values()].join()).toContain('two');
});
```

The kit has `fakeContext` (the whole context in memory), `memoryDisk`, `fixedClock`, `fakeShell`,
`fakeChat`, `fakeMailbox` and `fakeBrowser`. Cover each exported function's happy path and one refusal,
each state file it reads (valid, missing, corrupt), and assert values, not snapshots. No network, no
sleeps: move the clock.

## Scenarios: given this event, what do I do

For behavior that spans capabilities, write a scenario (`scenarios/<name>.test.ts`): wake once on an
eval fixture with a scripted brain and assert what you left behind (`runScenario`, `worldScript` in
`testing/scenario.ts`). Run them with `bun run scenarios`.

## Accumulate

Your capabilities and tests are a library that grows. `myCapabilities` lists it: each capability's
functions, the tests beside it, which are `untested`, and how land's latest check came out. Read it
before writing code: call what is there. A one-off script is fine once; when it works twice, promote
it: a function with `Needs`, a doc comment and a test, then call that. Give an untested capability its
test before you change anything else in it.

## Running and reading failures

`bun test path/to/file.test.ts` for one file; `bun run check` is what `land` runs. A failing test's
name is in the refusal land gives you, and in your Activity under the tests digest.
