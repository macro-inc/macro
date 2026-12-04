import 'temporal-polyfill/global';
import { afterEach, beforeEach, expect, test } from 'bun:test';
import {
  existsSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SessionManager } from '@earendil-works/pi-coding-agent';
import { sessionFiles } from '../sessions.ts';
import { transcripts } from '../transcripts.ts';

let root = '';
beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'transcripts-'));
});
afterEach(() => {
  rmSync(root, { recursive: true, force: true });
});

const id = '0190e3b0-0000-7000-8000-0000000000a9';
const png = Buffer.from('a screenshot').toString('base64');

const rig = () => {
  const sessions = sessionFiles({
    directory: join(root, 'run'),
    cwd: root,
    join,
    now: () => '2026-12-01T10:00:00Z',
  });
  const copies = transcripts({
    live: sessions.file,
    committedDirectory: join(root, 'private'),
    blobDirectory: join(root, 'blobs'),
    secrets: async () => [
      { name: 'MACRO_API_KEY', value: 'macro-key-0123456789' },
    ],
    join,
  });
  return { sessions, copies };
};

test('the committed copy is the session, scrubbed, entry by entry, and copying again copies only what is new', async () => {
  const { sessions, copies } = rig();
  const manager = sessions.open('wake', id);
  manager.appendMessage({
    role: 'user',
    content: [{ type: 'text', text: 'my key is macro-key-0123456789' }],
    timestamp: 0,
  });
  manager.appendMessage({
    role: 'toolResult',
    toolCallId: 'call-1',
    toolName: 'read',
    content: [{ type: 'image', data: png, mimeType: 'image/png' }],
    isError: false,
    timestamp: 0,
  });
  expect(await copies.copy('wake', id)).toEqual({ entries: 3, redactions: 1 });
  const committed = join(root, 'private', 'wake', '2026-12', `${id}.jsonl`);
  expect(copies.committed('wake', id)).toBe(committed);
  const text = readFileSync(committed, 'utf8');
  expect(text).not.toContain('macro-key-0123456789');
  expect(text).toContain('…[redacted MACRO_API_KEY]');
  expect(text).not.toContain(png);
  const [blob] = readdirSync(join(root, 'blobs'));
  expect(blob).toMatch(/^[0-9a-f]{64}\.png$/);
  expect(readFileSync(join(root, 'blobs', blob ?? ''), 'utf8')).toBe(
    'a screenshot'
  );

  expect(await copies.copy('wake', id)).toEqual({ entries: 0, redactions: 0 });
  manager.appendCustomEntry('macro.end', { outcome: 'done' });
  expect(await copies.copy('wake', id)).toEqual({ entries: 1, redactions: 0 });
  expect(
    readFileSync(committed, 'utf8').split('\n').filter(Boolean)
  ).toHaveLength(4);
});

test('the committed copy opens as a Pi session, with the same entries', async () => {
  const { sessions, copies } = rig();
  const manager = sessions.open('job', id);
  manager.appendMessage({
    role: 'user',
    content: [{ type: 'text', text: 'do the job' }],
    timestamp: 0,
  });
  await copies.copy('job', id);
  const path = copies.committed('job', id) ?? '';
  expect(existsSync(path)).toBe(true);
  const reopened = SessionManager.open(path, join(root, 'elsewhere'), root);
  expect(reopened.getSessionId()).toBe(id);
  expect(reopened.getLeafId()).toBe(manager.getLeafId());
});
