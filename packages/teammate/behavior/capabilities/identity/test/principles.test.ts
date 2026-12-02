import { expect, test } from 'bun:test';
import { describedBy } from '../index.ts';
import {
  principlesProblems,
  readPrinciples,
  starterPrinciples,
} from '../principles.ts';

const files = (entries: Readonly<Record<string, string>>) => ({
  disk: {
    read: async (path: string) => entries[path],
    write: async () => undefined,
  },
  join: (...parts: readonly string[]) => parts.join('/'),
  config: { root: '/agent', identity: { name: 'Ada' } },
});

test('the starter set fits the size check, with the job first when the invite gave one', () => {
  const starter = starterPrinciples({
    jobDescription: 'Run the\nweekly report',
    personality: '',
  });
  expect(starter).toContain(
    "- What I'm here for: Run the weekly report\n- My owner's goals come first"
  );
  expect(principlesProblems(starter)).toEqual([]);
  expect(principlesProblems(starterPrinciples(undefined))).toEqual([]);
});

test('principles that are too long or have too few bullets fail the size check', () => {
  expect(principlesProblems('- one\n- two')).toEqual(['2 bullets; 5 to 12']);
  const long = Array.from({ length: 6 }, () => `- ${'word '.repeat(60)}`).join(
    '\n'
  );
  expect(principlesProblems(long)).toEqual(['366 words; at most 300']);
});

test("the teammate's own PRINCIPLES.md wins over the starter set", async () => {
  expect(
    await readPrinciples(files({ '/agent/PRINCIPLES.md': '# Mine\n\n- a\n' }))
  ).toBe('# Mine\n\n- a');
  expect(
    await readPrinciples(
      files({
        '/agent/PRINCIPLES.md': '  \n',
        '/agent/config/persona.json': JSON.stringify({
          jobDescription: 'Triage support',
          personality: 'calm',
        }),
      })
    )
  ).toContain("- What I'm here for: Triage support");
});

test('the persona words its voice and style when it has them', () => {
  const text = describedBy('Ada', {
    jobDescription: '',
    personality: '',
    voice: 'Short and plain.',
    style: 'Says what it will do first.',
  });
  expect(text).toContain('## How I sound\n\nShort and plain.');
  expect(text).toContain('## My working style\n\nSays what it will do first.');
});

test("a persona that can't be read leaves the starter set without a job, never a failed start", async () => {
  const text = await readPrinciples(
    files({ '/agent/config/persona.json': '{ not json' })
  );
  expect(text).toBe(starterPrinciples(undefined));
});
