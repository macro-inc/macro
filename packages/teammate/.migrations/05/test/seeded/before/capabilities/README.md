# Your own capabilities

Each is `<name>/index.ts`, exporting `capability`: a `module(...)` (from
`@macro-inc/muppet/core/capability`) of functions whose first parameter is
the agent's `Context` (from `@macro-inc/teammate/behavior/index.ts`). They
join the catalog beside the teammate package's at the next start.

```ts
import { module } from '@macro-inc/muppet/core/capability';
import type { Context } from '@macro-inc/teammate/behavior/index.ts';

/** Greets someone, as the agent. */
export const hello = async (context: Context, { name }: { readonly name: string }) =>
  `hello ${name}, from ${context.config.identity.name}`;

export const capability = module({
  name: 'hello',
  summary: 'Says hello.',
  file: import.meta.path,
  functions: { hello },
});
```

Write and test one in a worktree, and bring it in with `bin/agent land`.
