/**
 * Keeps RULES.md honest: every example program in its section 5 behaves as
 * the document says, under config/sdk-slice.json.
 */

import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { analyze, methodNames } from '../src/analyze';
import { loadConfig } from '../src/config';

const CONFIG = loadConfig(
  join(import.meta.dir, '..', 'config', 'sdk-slice.json')
);
const RULES = readFileSync(join(import.meta.dir, '..', 'RULES.md'), 'utf8');
const EXAMPLES = RULES.slice(RULES.indexOf('## 5. Examples'));

describe('RULES.md accepted examples', () => {
  const blocks = [...EXAMPLES.matchAll(/```js\n([\s\S]*?)```/g)].map(
    (m) => m[1]!
  );
  for (const block of blocks) {
    const expected = block.match(/^\/\/ -> (.*)$/m)?.[1];
    const rejectedRule = block.match(/^\/\/ rejected: (T\d+|[SFDB]\d+)/m)?.[1];
    test(block.split('\n')[0]!, () => {
      const result = analyze(block, CONFIG);
      if (expected !== undefined) {
        if (!result.ok)
          throw new Error(`refused: ${JSON.stringify(result.errors[0])}`);
        expect(methodNames(result)).toEqual(
          expected
            .split(',')
            .map((s) => s.trim())
            .sort()
        );
      } else {
        expect(rejectedRule).toBeDefined();
        expect(result.ok).toBe(false);
        if (!result.ok) expect(result.errors[0]?.rule).toBe(rejectedRule!);
      }
    });
  }
});

describe('RULES.md rejected examples', () => {
  const rows = [...EXAMPLES.matchAll(/^\| `(.+)` \| (.+) \|$/gm)];
  for (const [, program, cell] of rows) {
    const source = program!.replaceAll('\\|', '|');
    const rules = cell!.startsWith('grammar')
      ? ['G']
      : cell!
          .split(':')[0]!
          .split('/')
          .map((r) => r.trim());
    test(source, () => {
      const result = analyze(source, CONFIG);
      expect(result.ok).toBe(false);
      if (!result.ok) expect(rules).toContain(result.errors[0]!.rule);
    });
  }
});
