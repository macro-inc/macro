# Testing the brain

A teammate's brain is code it can change, so a change to it ships with a test
and `land` refuses a red one (`bun run check` = typecheck + `bun test`, run on
the exact SHA). This is how to write them.

## Writing capabilities

A capability is a **pure TypeScript function `(needs, args) => result`**, like
the ones in `behavior/capabilities/browser/index.ts`:

```ts
type Needs = Pick<Base, 'disk' | 'clock' | 'join' | 'state'>;

/** Remembers a note under a title; the same title replaces it. (This comment is what the model reads.) */
export const remember = async (
  needs: Needs,
  { title, body }: { readonly title: string; readonly body: string }
): Promise<{ readonly id: string }> => { ... };
```

- **Narrow typed `Needs`**: `Pick<Base, ...>` of only what it uses. A function
  that says it needs the disk and the clock can be tested with just those.
- **A typed args object and a typed result**: no `any`, no loose records.
- **The doc comment is the model-facing doc**: what it does, what it returns,
  when not to use it. Write it for the agent that will call it.
- **No hidden globals**: no `process.env`, `Date.now()`, `fetch`, `fs` or
  `Bun.spawn` outside `needs`. If it needs the world, add the port to `Needs`.
- **One test beside it**: `test/<name>.test.ts` calls it with fakes from the
  testing kit as `needs`. Write the test first, or with the function.

### Accumulate, don't throw away

Your capabilities and their tests are a growing library in your brain
(`behavior/capabilities/<area>/`), reused by later scripts. A one-off script is
fine once; **when a script works twice, promote it to a tested capability**
(a function with `Needs`, a doc comment and a test) and call that instead of
pasting the script again.

## The kit: `testing/`

Import it with a relative path; it has no network, no real clock and no real disk.

```ts
import { day, fakeContext, ran } from '../../../../testing/index.ts';

const context = fakeContext({ start: '2026-12-01T10:00:00Z' });
context.disk.seed('/agent/config/memory.json', '{}');   // put a file there
await remember(context, { title: 'Plan', body: 'Ship it.' });
expect(context.disk.files.get('/agent/state/memory/shared/plan.md')).toContain('Ship it.');
context.clock.advance(3 * day);                          // move time
```

| Fake | What it gives you |
| --- | --- |
| `fakeContext(over?)` | The whole `Base` in memory: paths of an agent whose repository is `/agent`, `disk`, `clock`, `shell`, credentials, log, state, config. `macro()` and `relay()` throw "this test didn't expect it" until you pass your own. |
| `memoryDisk(initial?, clock?)` | Files in a `Map` (`.files`), `seed()`; modified times follow the clock. |
| `fixedClock(start)` | `now()`, `advance(ms)`; `sleep` advances. |
| `fakeShell(answer?)` | Runs nothing; `answer(argv)` says what a command printed (`ran(code, stdout)`); `.commands` is what was asked. |
| `settings(over?)` | An `agent.json` for a fake agent. |

Faking Macro, the mailbox and the browser, and the fixture builders for a
message, person, wake and job, come with the scenario runner (they share the
eval world's fixtures rather than fork them).

Override a part by passing it: `fakeContext({ shell: fakeShell((argv) => ... ) })`.
To watch a call, wrap the part: `{ ...context, disk: { ...context.disk, read: spy } }`.

## Conventions

- Tests live in `test/` beside what they test, named after the behavior
  (`recalls-by-keyword.test.ts`), not the file.
- Every exported capability function: the happy path and one refusal.
- Every state file it reads: valid, missing or legacy, corrupt.
- Every migration: up, down, and up again on a fixture tree.
- Every prompt: the snapshot in `behavior/prompt` (update it on purpose, and
  read the diff; never `--update-snapshots` blindly).
- Assert values, not snapshots, for behavior. No sleeps, no spin-polling, no
  network: move the clock, or wait on a real primitive.
- A change that adds a capability, skill or migration with no test beside it is
  refused by `land` ("add a test beside it"); state a reason in the commit to
  waive it.

## Runner

`bun test` (`bun run test`). Its API is vitest's (`describe`, `it`/`test`,
`expect`, `vi`-style mocks), so write tests in the vitest style and import
from `bun:test`. We run bun test, not vitest itself: it is what the package
and every brain already run, has no extra install, and the same files would
run under vitest with an import change.

## Next

Scenario tests (given this event, the agent does X, on the eval world with a
scripted brain), the `land` gates for them, a `write-brain-tests` skill and a
test result in Activity are the next PRs of mac-goz5.59.
