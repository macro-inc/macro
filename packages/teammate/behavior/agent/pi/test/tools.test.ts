import { expect, test } from 'bun:test';
import { guardCall } from '../tools.ts';

test("the guards see Pi's calls by the model's names, with a file's path made absolute", () => {
  expect(guardCall('bash', { command: 'ls', timeout: 90 }, '/w')).toEqual({
    tool: 'bash',
    input: { command: 'ls', timeout: 90 },
  });
  expect(guardCall('edit', { path: 'a.md', edits: [] }, '/w')).toEqual({
    tool: 'edit',
    input: { edits: [], path: '/w/a.md' },
  });
  expect(guardCall('read', { path: '/etc/hosts' }, '/w')).toEqual({
    tool: 'read',
    input: { path: '/etc/hosts' },
  });
  expect(guardCall('RunCapabilityScript', { source: 'x' }, '/w')).toEqual({
    tool: 'RunCapabilityScript',
    input: { source: 'x' },
  });
  expect(guardCall('mcp__computer-use-linux__click', { x: 1 }, '/w')).toEqual({
    tool: 'mcp__computer-use-linux__click',
    input: { x: 1 },
  });
});
