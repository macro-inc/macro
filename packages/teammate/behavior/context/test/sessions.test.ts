import { afterEach, beforeEach, expect, test } from 'bun:test';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { sessionFiles } from '../sessions.ts';

let root = '';
beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'sessions-'));
});
afterEach(() => {
  rmSync(root, { recursive: true, force: true });
});

const id = '0190e3b0-0000-7000-8000-0000000000e1';

const store = () =>
  sessionFiles({
    directory: root,
    cwd: '/w',
    join,
    now: () => '2026-12-01T00:00:00Z',
  });

test("a new session's file is named after its id and holds its header", () => {
  const sessions = store();
  const manager = sessions.open('job', id);
  expect(manager.getSessionId()).toBe(id);
  expect(manager.getSessionFile()).toBe(join(root, 'job', `${id}.jsonl`));
  expect(JSON.parse(readFileSync(sessions.file('job', id), 'utf8'))).toEqual({
    type: 'session',
    version: 3,
    id,
    timestamp: '2026-12-01T00:00:00Z',
    cwd: '/w',
  });
});

test('a session open in this process is the one writer: a second open gets it', () => {
  const sessions = store();
  expect(sessions.open('wake', id)).toBe(sessions.open('wake', id));
});

test('a released session opens again from its file, where it left off', () => {
  const sessions = store();
  const first = sessions.open('job', id);
  first.appendMessage({
    role: 'user',
    content: [{ type: 'text', text: 'do the thing' }],
    timestamp: 0,
  });
  const leaf = first.getLeafId();
  sessions.release('job', id);
  const again = store().open('job', id);
  expect(again).not.toBe(first);
  expect(again.getSessionId()).toBe(id);
  expect(again.getLeafId()).toBe(leaf);
});
