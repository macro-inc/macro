import { expect, test } from 'bun:test';
import { stdioArgv } from '../stdio.ts';

const entry = {
  command: '/bin/mcp-sqlite',
  args: ['--db', '/d'],
  description: '',
};

test('under bubblewrap a stdio server dies with its sandbox', () => {
  expect(stdioArgv(['bwrap', '--dev-bind', '/', '/', '--'], entry)).toEqual([
    'bwrap',
    '--die-with-parent',
    '--dev-bind',
    '/',
    '/',
    '--',
    '/bin/mcp-sqlite',
    '--db',
    '/d',
  ]);
  expect(stdioArgv([], entry)).toEqual(['/bin/mcp-sqlite', '--db', '/d']);
});
