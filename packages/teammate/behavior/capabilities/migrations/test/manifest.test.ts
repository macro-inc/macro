import { expect, test } from 'bun:test';
import {
  covered,
  parseDocument,
  readManifest,
  withDecision,
  yamlString,
} from '../manifest.ts';

// As Macro commits a request: the source's fields, a comment, a key this
// runtime doesn't know, and the request's state.
const requested = `---
number: 2
title: 'config/screen.json: rename "size" to "resolution"'
why: The runtime reads "resolution" from 0.3 on and ignores "size".
requires: '>=0.3.0'          # teammate runtime that expects the new shape
touches:
- config/screen.json
- state/memory/screen
ask_owner: true
reversible: true
rollout: { batch: 3 }
status: requested
requested_at: 2026-12-02T10:00:00Z
decided_at:
decided_by: null
---

Your screen settings file names its size \`size\`; the runtime now calls it
\`resolution\`. This renames the key and keeps its value.
`;

test('a requested manifest reads', () => {
  const read = readManifest(requested);
  if (read.kind !== 'valid') throw new Error(read.error);
  expect(read.manifest).toEqual({
    number: 2,
    title: 'config/screen.json: rename "size" to "resolution"',
    why: 'The runtime reads "resolution" from 0.3 on and ignores "size".',
    requires: '>=0.3.0',
    touches: ['config/screen.json', 'state/memory/screen'],
    askOwner: true,
    reversible: true,
    status: 'requested',
    requestedAt: '2026-12-02T10:00:00Z',
    decidedAt: null,
    decidedBy: null,
    reason: null,
    commit: null,
  });
});

test('a decision rewrites only the state, in order, and keeps the rest byte for byte', () => {
  const document = parseDocument(requested);
  const written = withDecision(document, {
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
requires: '>=0.3.0'          # teammate runtime that expects the new shape
touches:
- config/screen.json
- state/memory/screen
ask_owner: true
reversible: true
status: declined
requested_at: 2026-12-02T10:00:00Z
decided_at: 2026-12-03T09:30:00Z
decided_by: 'macro|owner@example.com'
reason: 'it would undo the owner''s 4k setting: keep ''size'''
commit: null
rollout: { batch: 3 }
---

Your screen settings file names its size \`size\`; the runtime now calls it
\`resolution\`. This renames the key and keeps its value.
`);
  const reread = readManifest(written);
  if (reread.kind !== 'valid') throw new Error(reread.error);
  expect(reread.manifest).toMatchObject({
    status: 'declined',
    decidedBy: 'macro|owner@example.com',
    reason: "it would undo the owner's 4k setting: keep 'size'",
    commit: null,
  });
  // Written again, it reads the same: the round trip is stable.
  expect(
    withDecision(reread.document, {
      status: 'declined',
      decidedAt: '2026-12-03T09:30:00Z',
      decidedBy: 'macro|owner@example.com',
      reason: "it would undo the owner's 4k setting: keep 'size'",
      commit: null,
    })
  ).toBe(written);
});

test('flow lists, double quotes and a source manifest with no state', () => {
  const read = readManifest(`---
number: 10
title: "AGENT.md: a \\"Calls\\" section"
why: Calls moved.
touches: [AGENT.md, 'config/a b.json']
ask_owner: false
reversible: false
---
body`);
  if (read.kind !== 'valid') throw new Error(read.error);
  expect(read.manifest).toMatchObject({
    number: 10,
    title: 'AGENT.md: a "Calls" section',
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
touches: [.migrations/01/main.ts]
ask_owner: true
reversible: true
---
`).kind
  ).toBe('invalid');
  expect(
    readManifest(`---
number: 1
title: t
why: w
touches: [a]
ask_owner: maybe
reversible: true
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
