// biome-ignore-all lint/suspicious/noTemplateCurlyInString: the starter's file, as text
import { createHash } from 'node:crypto';
import { constants } from 'node:fs';
import { open, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

/**
 * `capabilities/README.md` as the starter has it now, and the SHA-256 of
 * every earlier text a brain could have been seeded with since the starter
 * became a thin repository over `@macro-inc/teammate`. A brain's file still
 * at one of those is untouched since, so it takes the text now; any other
 * text is the teammate's own and stays.
 */
const path = join('capabilities', 'README.md');
const current =
  "# Your own capabilities\n\nEach is `<name>/index.ts`, exporting `capability`: a `module(...)` (from\n`@macro-inc/muppet/core/capability`) of pure typed functions shaped\n`(needs, args) => result`. `needs` is a `Pick` of only the parts of the\nagent's context the function uses (`Base` from\n`@macro-inc/teammate/behavior/context/index.ts`), so a test can hand it just\nthose. They join the catalog beside the teammate package's at the next start.\n\n```ts\nimport { module } from '@macro-inc/muppet/core/capability';\nimport type { Base } from '@macro-inc/teammate/behavior/context/index.ts';\n\ntype Needs = Pick<Base, 'config'>;\n\n/** Greets someone, as the agent. Returns the greeting. */\nexport const hello = async (\n  needs: Needs,\n  { name }: { readonly name: string }\n): Promise<string> => `hello ${name}, from ${needs.config.identity.name}`;\n\nexport const capability = module({\n  name: 'hello',\n  summary: 'Says hello.',\n  file: import.meta.path,\n  functions: { hello },\n});\n```\n\nIts test goes beside it, in `<name>/test/<behavior>.test.ts`, using the\ntesting kit:\n\n```ts\nimport { expect, test } from 'bun:test';\nimport { fakeContext } from '@macro-inc/teammate/testing/index.ts';\nimport { hello } from '../index.ts';\n\ntest('greets by name, as the agent', async () => {\n  expect(await hello(fakeContext(), { name: 'Ada' })).toBe(\n    'hello Ada, from Sam Rivera'\n  );\n});\n```\n\nThese are your library: `myCapabilities` lists them, their tests, and which\nhave none. Call one before writing new code for the same job, and make a\nscript that worked twice a capability here. Write and test one in a\nworktree, and bring it in with `bin/agent land`: it refuses a new\ncapability without a test beside it, and a change to one that has none. The\n`write-brain-tests` skill has the details.\n";
const seeds: readonly string[] = [
  '6ff367b5efdfe0698fbe84e1b2d65fe6af5d96badbf7fd726cda4ecf289fbfcd',
];

const { O_RDONLY, O_WRONLY, O_TRUNC, O_NOFOLLOW, O_NONBLOCK } = constants;

const sha256 = (bytes: Buffer): string =>
  createHash('sha256').update(bytes).digest('hex');

/** A regular file's bytes; none for a missing file, a symlink or anything else that isn't one. */
const regular = async (file: string): Promise<Buffer | undefined> => {
  try {
    await using opened = await open(file, O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
    if (!(await opened.stat()).isFile()) return undefined;
    return await opened.readFile();
  } catch (error) {
    const code = (error as NodeJS.ErrnoException).code;
    if (code === 'ENOENT' || code === 'ELOOP' || code === 'ENOTDIR')
      return undefined;
    throw error;
  }
};

/** The seeded README takes the starter's text now; an edited or missing one stays as it is. */
export const apply = async (repo: string): Promise<boolean> => {
  const bytes = await regular(join(repo, path));
  if (bytes === undefined || !seeds.includes(sha256(bytes))) return false;
  await writeFile(join(repo, path), current, {
    flag: O_WRONLY | O_TRUNC | O_NOFOLLOW | O_NONBLOCK,
  });
  return true;
};
