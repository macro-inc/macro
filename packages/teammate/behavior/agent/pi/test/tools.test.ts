import { expect, test } from 'bun:test';
import { guardCall } from '../tools.ts';

test("Pi's calls are shown to the guards as Claude Code's", () => {
  expect(guardCall('bash', { command: 'ls', timeout: 90 }, '/w')).toEqual({
    tool: 'Bash',
    input: { command: 'ls', timeout: 90_000 },
  });
  expect(guardCall('edit', { path: 'a.md', edits: [] }, '/w')).toEqual({
    tool: 'Edit',
    input: { edits: [], file_path: '/w/a.md' },
  });
  expect(guardCall('read', { path: '/etc/hosts' }, '/w')).toEqual({
    tool: 'Read',
    input: { file_path: '/etc/hosts' },
  });
  expect(guardCall('RunCapabilityScript', { source: 'x' }, '/w')).toEqual({
    tool: 'mcp__agent__RunCapabilityScript',
    input: { source: 'x' },
  });
  expect(guardCall('mcp__computer-use-linux__click', { x: 1 }, '/w')).toEqual({
    tool: 'mcp__computer-use-linux__click',
    input: { x: 1 },
  });
});
