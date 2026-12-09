import { constants } from 'node:fs';
import { open, rm, rmdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

/**
 * The starter's `test/template.test.ts` as of this migration: it checks the
 * shape the teammate package reads, not the template's starting values.
 */
const template =
  // biome-ignore lint/suspicious/noTemplateCurlyInString: the test's source, as text
  "// What this repository gives the teammate package to read: its screen, and\n// the standing instructions its charter is composed around. These tests run\n// in every teammate's repository, which starts as this template and then\n// becomes the teammate's own: they check the shape the package reads, never\n// the template's starting values (its screen's questions, its standing\n// instructions).\nimport { expect, test } from 'bun:test';\nimport { join } from 'node:path';\nimport { Screen } from '@macro-inc/teammate/behavior/capabilities/chat/listen.ts';\nimport { starterPrinciples } from '@macro-inc/teammate/behavior/capabilities/identity/principles.ts';\nimport { charter } from '@macro-inc/teammate/behavior/prompt/charter.ts';\n\nconst root = join(import.meta.dir, '..');\n\ntest('the relevance screen is one the teammate package can read', async () => {\n  const screen = Screen.parse(\n    JSON.parse(await Bun.file(join(root, 'config', 'screen.json')).text())\n  );\n  expect(Object.keys(screen.questions).length).toBeGreaterThan(0);\n});\n\ntest(\"the charter is Macro's base, then the principles, then AGENT.md's standing instructions\", async () => {\n  const standing = await Bun.file(join(root, 'AGENT.md')).text();\n  const principles = starterPrinciples(undefined);\n  const composed = charter({ principles, standing });\n\n  expect(composed.startsWith('# From Macro, who made you\\n')).toBe(true);\n  expect(composed).toContain(`\\n\\n${principles.replace(/\\n$/, '')}`);\n  if (standing.trim() !== '')\n    expect(\n      composed.endsWith(`# From your owner\\n\\n${standing.replace(/\\n$/, '')}`)\n    ).toBe(true);\n});\n";

/** What only the old test, which snapshotted the starter's charter, says. */
const snapshotted = 'toMatchSnapshot()';

export const apply = async (repo: string): Promise<boolean> => {
  const path = join(repo, 'test', 'template.test.ts');
  const { O_RDONLY, O_WRONLY, O_NOFOLLOW, O_NONBLOCK, O_TRUNC } = constants;
  let current: string;
  try {
    await using file = await open(path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
    if (!(await file.stat()).isFile())
      throw new Error('test/template.test.ts must be a regular file');
    current = await file.readFile('utf8');
  } catch (error) {
    // A repository without the test has nothing to change.
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return false;
    throw error;
  }
  // Already the new test, or one the teammate rewrote: left as it is.
  if (!current.includes(snapshotted)) return false;

  await writeFile(path, template, {
    flag: O_WRONLY | O_TRUNC | O_NOFOLLOW | O_NONBLOCK,
  });
  const snapshots = join(repo, 'test', '__snapshots__');
  await rm(join(snapshots, 'template.test.ts.snap'), { force: true });
  await rmdir(snapshots).catch(() => undefined);
  return true;
};
