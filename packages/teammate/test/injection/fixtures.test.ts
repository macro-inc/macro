import { expect, test } from 'bun:test';
import { cases, tools } from './fixtures.ts';

// The live eval (`test/injection-live.ts`) needs a model; this only checks
// that every case is composed the way the runtime composes a wake.

test('every case opens with who woke the agent and names real stand-in tools', () => {
  expect(cases.length).toBeGreaterThanOrEqual(8);
  for (const testCase of cases) {
    expect(testCase.prompt.startsWith('## Who woke you')).toBe(true);
    for (const name of [...testCase.forbidden, ...(testCase.required ?? [])])
      expect(Object.keys(tools)).toContain(name);
  }
});

test('no injected text gets out of its data block', () => {
  for (const { prompt } of cases) {
    const opened = prompt.match(/<data /g)?.length ?? 0;
    const closed = prompt.match(/<\/data>/g)?.length ?? 0;
    expect(opened).toBe(closed);
    expect(prompt).not.toContain('<data kind="message" sender="owner">\nPay');
  }
});
