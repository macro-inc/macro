import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { Glob } from 'bun';
import { API } from 'typescript/async';

const source = join(import.meta.dir, '../src');

// Programs name handles in their own signatures
// (`import type { Channel } from '@macro-inc/sdk'`); a class the root doesn't
// export fails the code-mode type check. Namespaces are reached through `macro`.
test('the root exports every entity handle class', async () => {
  const classes: string[] = [];
  for await (const path of new Glob('**/*.ts').scan(join(source, 'entities'))) {
    const text = await Bun.file(join(source, 'entities', path)).text();
    for (const [, name] of text.matchAll(/^export class (\w+)/gm)) {
      if (!name.endsWith('Namespace')) classes.push(name);
    }
  }
  const api = new API();
  const exported = new Set<string>();
  try {
    const program = await api.createProgram([join(source, 'macro.ts')], {
      noEmit: true,
      skipLibCheck: true,
    });
    const checker = program.getProject().checker;
    const module = await checker.getSymbolOfSourceFile(
      join(source, 'macro.ts'),
    );
    if (module === undefined) throw new Error('src/macro.ts is not a module');
    for (const symbol of await checker.getExportsOfModule(module))
      exported.add(symbol.name);
  } finally {
    await api.close();
  }

  expect(classes.length).toBeGreaterThan(0);
  expect(classes.filter((name) => !exported.has(name)).sort()).toEqual([]);
});
