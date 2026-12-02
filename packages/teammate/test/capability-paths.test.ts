import { expect, test } from 'bun:test';
import { readdirSync } from 'node:fs';
import { join } from 'node:path';
import { checker } from '@macro-inc/muppet/utilities/scripts';
import typescript from 'typescript';

const root = join(import.meta.dir, '..');
const areas = readdirSync(join(root, 'behavior', 'capabilities')).filter(
  (area) =>
    typescript.sys.fileExists(
      join(root, 'behavior', 'capabilities', area, 'index.ts')
    )
);

test('every capability area has the path scripts guess', () => {
  for (const area of areas)
    expect(
      typescript.sys.fileExists(join(root, 'capabilities', area, 'index.ts'))
    ).toBe(true);
});

test('a script importing the guessed paths type-checks', () => {
  const check = checker({ typescript, config: join(root, 'tsconfig.json') });
  const script = join(root, 'test', 'guessed-paths-script.ts');
  const errors = check.check({
    [script]: `import { postMessage } from '@macro-inc/teammate/capabilities/chat';
import { myEmailAddress } from '${join(root, 'capabilities', 'mailbox', 'index.ts')}';
import { snapshot } from '../capabilities/browser/index.ts';
export const used = [postMessage, myEmailAddress, snapshot];
`,
  });
  expect(errors).toBeUndefined();
});

test('the guessed path is the same module, not a copy', async () => {
  const guessed = await import('@macro-inc/teammate/capabilities/chat');
  const real = await import('../behavior/capabilities/chat/index.ts');
  expect(guessed.postMessage).toBe(real.postMessage);
});
