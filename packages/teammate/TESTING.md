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
(`capabilities/<name>/`), reused by later scripts. `myCapabilities` lists it:
each capability's functions, the tests beside it, which have none
(`untested`), and how the latest check land ran came out; `aboutMe` names
them, and every wake says to reuse them. A one-off script is fine once;
**when a script works twice, promote it to a tested capability** (a function
with `Needs`, a doc comment and a test) and call that instead of pasting the
script again.

## The kit: `testing/`

No network, no real clock, no real disk. In this package import it by relative
path; from your own capability, as `@macro-inc/teammate/testing/index.ts`.

```ts
import { day, fakeContext } from '@macro-inc/teammate/testing/index.ts';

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
| `fixedClock(start)` | `now()`, `advance(ms)`; `sleep` advances. `day` is a day in ms. |
| `fakeShell(answer?)` | Runs nothing; `answer(argv)` says what a command printed (`ran(code, stdout)`); `.commands` is what was asked. |
| `fakeChat({ decided?, over? })` | Macro's chat port: `.said` records posts, DMs, replies and reactions; `.lines` is the scene (`context`/`since` read it); `decide` answers from `decided`. |
| `fakeMailbox(address?)` | `.inbox` is the scene, `.sent` records sends; nothing is delivered. |
| `fakeBrowser(answer?)` | The browser's `step` port: `answer(step)` says what each step shows (`page({...})`), `.steps` records them. |
| `settings(over?)` | An `agent.json` for a fake agent. |

Capabilities use these ports (`chat`, `mailbox`, `browser`), not the Macro SDK
itself; the thin SDK adapters (`macro.ts`) are tested through them. Override a
part by passing it: `fakeContext({ shell: fakeShell((argv) => ...) })`. To watch
a call, wrap the part: `{ ...context, disk: { ...context.disk, read: spy } }`.

## Scenarios: given this event, the agent does X

For behavior that spans capabilities, `testing/scenario.ts` wakes the agent
once on the eval world (`eval/`, the stand-ins mirror the real capabilities)
with a brain you script instead of a model, so it is deterministic and free:

```ts
const run = await runScenario(fixtureById('chat-dm-checklist'), async ({ execute }) => {
  const done = await execute(worldScript({ chat: ['postMessage'] }, "  return postMessage(context, { channelId: 'dm:macro|owner@eval.example', text: '…' });"));
  return done.kind;
});
expect(run.checks.every(({ passed }) => passed)).toBe(true);
expect(run.effects).toEqual([expect.objectContaining({ kind: 'posted' })]);
```

Scenarios live in `scenarios/` (`bun run scenarios` runs just those; `bun run
check` runs them with everything else). Assert outcomes (posts, mail, files,
commits), not prose. Model-backed runs are the eval's job (`bin/agent eval`),
never a gate. A skill's recorded runs are replayed with `replay` (see
`skills/tidy-memory/test/`).

## Conventions

- Tests live in `test/` beside what they test, named after the behavior
  (`recalls-by-keyword.test.ts`), not the file.
- Every exported capability function: the happy path and one refusal.
- Every state file it reads: valid, missing or legacy, corrupt.
- Every migration (`.migrations/<NN>/`, forward-only and idempotent: see
  `docs/design/brain-migrations.md`): cases under `test/<case>/before|after`;
  the catalog check runs them in `bun run check`.
- Every prompt: the snapshot in `behavior/prompt` (update it on purpose, and
  read the diff; never `--update-snapshots` blindly).
- Assert values, not snapshots, for behavior. No sleeps, no spin-polling, no
  network: move the clock, or wait on a real primitive.

## What land checks

- `land` runs `bun run check` on the exact SHA; red refuses and main doesn't move.
- Before the check, a branch that **adds** a file under `capabilities/<name>/`,
  `behavior/capabilities/<area>/`, `skills/<name>/skill.ts` or
  `.migrations/<NN>/main.ts` without changing a test under the same directory
  is refused: "add a test beside it". So is one that **changes** such a file
  while its directory has no test at all in the commit, so untested code
  doesn't keep growing. Waive either with a `No-Test: <why>` trailer on the
  last commit, and mean it.
- Every check, and every refusal for a missing test, is one typed line in
  `state/jobs/tests/<date>.jsonl` (sha, outcome, pass/fail/skip, failing test
  names), committed like the wakes digest. The owner's Activity tab reads the
  work log instead: land also writes a `tests` row there (`work-log/wire.ts`,
  `jobs/tests.ts` `workLogRow`; failing names are cut to fit the harness's
  2048-byte detail). The raw line also goes to the `tests` log
  (`state/log/tests.jsonl`, not committed).
- Each check is one `agent.brain.tests` span, as long as the check took:
  `tests.outcome`, `tests.count`, `tests.passed`, `tests.failed`,
  `tests.skipped` and `tests.sha`, failed unless it passed.

## Runner

`bun test` (`bun run test`). Its API is vitest's (`describe`, `it`/`test`,
`expect`, `vi`-style mocks), so write tests in the vitest style and import
from `bun:test`. We run bun test, not vitest itself: it is what the package
and every brain already run, has no extra install, and the same files would
run under vitest with an import change.
