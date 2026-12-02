import { expect, test } from 'bun:test';
import {
  covered,
  parseDocument,
  readManifest,
  withDecision,
  yamlString,
} from '../manifest.ts';

const body = `
Your screen settings file names its size \`size\`; the runtime now calls it
\`resolution\`. This renames the key and keeps its value.
`;

// As the runtime carries one: the source's fields, a multi-line owner
// message, a comment, a key this runtime doesn't know, and no state.
const source = `---
number: 2
title: 'config/screen.json: rename "size" to "resolution"'
why: The runtime reads "resolution" from 0.3 on and ignores "size".
owner_message: |
  My runtime now calls my screen's size "resolution".
  Shall I rename it? Nothing else changes.
requires: '>=0.3.0'          # teammate runtime that expects the new shape
touches:
- config/screen.json
- state/memory/screen
reversible: true
rollout: { batch: 3 }
---
${body}`;

test('a source manifest reads, asking the owner by default', () => {
  const read = readManifest(source);
  if (read.kind !== 'valid') throw new Error(read.error);
  expect(read.manifest).toEqual({
    number: 2,
    title: 'config/screen.json: rename "size" to "resolution"',
    why: 'The runtime reads "resolution" from 0.3 on and ignores "size".',
    ownerMessage:
      'My runtime now calls my screen\'s size "resolution".\nShall I rename it? Nothing else changes.\n',
    requires: '>=0.3.0',
    touches: ['config/screen.json', 'state/memory/screen'],
    askOwner: true,
    reversible: true,
    status: null,
    decidedAt: null,
    decidedBy: null,
    reason: null,
    commit: null,
  });
  expect(read.document.body).toBe(body);
});

test('a source manifest needs an owner message', () => {
  const without = source.replace(/owner_message: \|\n( {2}.*\n)+/, '');
  expect(without).not.toContain('owner_message');
  expect(readManifest(without).kind).toBe('invalid');
});

test('an answer writes the state after the source, keeps the rest byte for byte, and replaces an earlier answer', () => {
  const failed = withDecision(parseDocument(source), {
    status: 'failed',
    decidedAt: '2026-12-03T09:00:00Z',
    decidedBy: 'agent',
    reason: 'apply timed out',
    commit: null,
  });
  const written = withDecision(parseDocument(failed), {
    status: 'declined',
    decidedAt: '2026-12-03T09:30:00Z',
    decidedBy: 'macro|owner@example.com',
    reason: "it would undo the owner's 4k setting: keep 'size'",
    commit: null,
  });
  expect(written).toBe(`---
number: 2
title: 'config/screen.json: rename "size" to "resolution"'
why: The runtime reads "resolution" from 0.3 on and ignores "size".
owner_message: |
  My runtime now calls my screen's size "resolution".
  Shall I rename it? Nothing else changes.
requires: '>=0.3.0'          # teammate runtime that expects the new shape
touches:
- config/screen.json
- state/memory/screen
reversible: true
status: declined
decided_at: 2026-12-03T09:30:00Z
decided_by: 'macro|owner@example.com'
reason: 'it would undo the owner''s 4k setting: keep ''size'''
commit: null
rollout: { batch: 3 }
---
${body}`);
  const reread = readManifest(written);
  if (reread.kind !== 'valid') throw new Error(reread.error);
  expect(reread.manifest).toMatchObject({
    status: 'declined',
    decidedBy: 'macro|owner@example.com',
    reason: "it would undo the owner's 4k setting: keep 'size'",
    commit: null,
  });
});

test('flow lists, double quotes and a folded owner message', () => {
  const read = readManifest(`---
number: 10
title: "AGENT.md: a \\"Calls\\" section"
why: Calls moved.
owner_message: >-
  I'd add a "Calls" section
  to my instructions.
touches: [AGENT.md, 'config/a b.json']
ask_owner: false
reversible: false
---
body`);
  if (read.kind !== 'valid') throw new Error(read.error);
  expect(read.manifest).toMatchObject({
    number: 10,
    title: 'AGENT.md: a "Calls" section',
    ownerMessage: 'I\'d add a "Calls" section to my instructions.',
    touches: ['AGENT.md', 'config/a b.json'],
    askOwner: false,
    requires: null,
    status: null,
  });
  expect(read.document.body).toBe('body');
});

test('what is not a manifest says why', () => {
  expect(readManifest('no frontmatter').kind).toBe('invalid');
  expect(
    readManifest(`---
number: 1
title: t
why: w
owner_message: m
touches: [.migrations/01/main.ts]
reversible: true
---
`).kind
  ).toBe('invalid');
  expect(
    readManifest(`---
number: 1
title: t
why: w
owner_message: m
touches: [a]
ask_owner: maybe
reversible: true
---
`).kind
  ).toBe('invalid');
  expect(
    readManifest(`---
number: 1
title: t
why: w
owner_message: m
touches: [a]
reversible: true
status: requested
---
`).kind
  ).toBe('invalid');
});

test('strings that would read back as something else are quoted', () => {
  expect(yamlString('agent')).toBe('agent');
  expect(yamlString('2026-12-03T09:30:00Z')).toBe('2026-12-03T09:30:00Z');
  expect(yamlString('3f2a9c')).toBe("'3f2a9c'");
  expect(yamlString('1234567')).toBe("'1234567'");
  expect(yamlString('true')).toBe("'true'");
  expect(yamlString('a: b')).toBe("'a: b'");
  expect(yamlString('two\nlines')).toBe("'two lines'");
});

test('touches cover a path or what is under it, never .migrations or secrets', () => {
  expect(covered(['config/screen.json'], 'config/screen.json')).toBe(true);
  expect(covered(['state/memory/'], 'state/memory/a/b.md')).toBe(true);
  expect(covered(['./config'], 'config/x.json')).toBe(true);
  expect(covered(['config/screen.json'], 'config/screen.json.bak')).toBe(false);
  expect(covered(['.migrations'], '.migrations/01/main.ts')).toBe(false);
  expect(covered(['secrets.enc.json'], 'secrets.enc.json')).toBe(false);
});
