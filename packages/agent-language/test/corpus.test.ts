/**
 * Runs the corpus in test/corpus:
 * - accept/*.js must be accepted;
 * - reject/*.js start with `// reject: <RULE>` and must be rejected with it;
 * - analyze/*.js start with `// calls: a, b` (the exact methods the analysis
 *   reports, under config/sdk-slice.json) or `// refuse: <RULE>`.
 */

import { describe, expect, test } from 'bun:test';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { accept } from '../src/accept';
import { analyze, methodNames } from '../src/analyze';
import { loadConfig } from '../src/config';

const CORPUS = join(import.meta.dir, 'corpus');
const CONFIG = loadConfig(
  join(import.meta.dir, '..', 'config', 'sdk-slice.json')
);

function programs(dir: string): [string, string][] {
  const path = join(CORPUS, dir);
  if (!existsSync(path)) return [];
  return readdirSync(path)
    .filter((f) => f.endsWith('.js'))
    .sort()
    .map((f) => [f, readFileSync(join(path, f), 'utf8')]);
}

function header(source: string, key: string): string | undefined {
  const first = source.split('\n')[0] ?? '';
  const match = first.match(new RegExp(`^//\\s*${key}:\\s*(.*)$`));
  return match?.[1]?.trim();
}

describe('accepted corpus', () => {
  for (const [file, source] of programs('accept'))
    test(file, () => {
      expect(accept(source)).toEqual({ ok: true });
    });
});

describe('rejected corpus', () => {
  for (const [file, source] of programs('reject'))
    test(file, () => {
      const rule = header(source, 'reject');
      expect(rule).toBeDefined();
      const result = accept(source);
      expect(result.ok).toBe(false);
      if (!result.ok) expect(result.errors[0]?.rule).toBe(rule!);
    });
});

describe('analyzer corpus', () => {
  for (const [file, source] of programs('analyze'))
    test(file, () => {
      const calls = header(source, 'calls');
      const refuse = header(source, 'refuse');
      expect(calls !== undefined || refuse !== undefined).toBe(true);
      const result = analyze(source, CONFIG);
      if (calls !== undefined) {
        if (!result.ok)
          throw new Error(`refused: ${JSON.stringify(result.errors[0])}`);
        const expected =
          calls === ''
            ? []
            : calls
                .split(',')
                .map((s) => s.trim())
                .sort();
        expect(methodNames(result)).toEqual(expected);
      } else {
        expect(result.ok).toBe(false);
        if (!result.ok) expect(result.errors[0]?.rule).toBe(refuse!);
      }
    });
});
