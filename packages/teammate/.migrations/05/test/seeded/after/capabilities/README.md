# Your own capabilities

Each is `<name>/index.ts`, exporting `capability`: a `module(...)` (from
`@macro-inc/muppet/core/capability`) of pure typed functions shaped
`(needs, args) => result`. `needs` is a `Pick` of only the parts of the
agent's context the function uses (`Base` from
`@macro-inc/teammate/behavior/context/index.ts`), so a test can hand it just
those. They join the catalog beside the teammate package's at the next start.

```ts
import { module } from '@macro-inc/muppet/core/capability';
import type { Base } from '@macro-inc/teammate/behavior/context/index.ts';

type Needs = Pick<Base, 'config'>;

/** Greets someone, as the agent. Returns the greeting. */
export const hello = async (
  needs: Needs,
  { name }: { readonly name: string }
): Promise<string> => `hello ${name}, from ${needs.config.identity.name}`;

export const capability = module({
  name: 'hello',
  summary: 'Says hello.',
  file: import.meta.path,
  functions: { hello },
});
```

Its test goes beside it, in `<name>/test/<behavior>.test.ts`, using the
testing kit:

```ts
import { expect, test } from 'bun:test';
import { fakeContext } from '@macro-inc/teammate/testing/index.ts';
import { hello } from '../index.ts';

test('greets by name, as the agent', async () => {
  expect(await hello(fakeContext(), { name: 'Ada' })).toBe(
    'hello Ada, from Sam Rivera'
  );
});
```

These are your library: `myCapabilities` lists them, their tests, and which
have none. Call one before writing new code for the same job, and make a
script that worked twice a capability here. Write and test one in a
worktree, and bring it in with `bin/agent land`: it refuses a new
capability without a test beside it, and a change to one that has none. The
`write-brain-tests` skill has the details.
