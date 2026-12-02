// The teammate broadcast files' rules and the send loop. Run by
// xtask_workflows' tests.

import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import {
  addedFiles,
  type Listing,
  mergedPullRequest,
  parseAdded,
  parseBroadcast,
  type Planned,
  requestBody,
  sendAll,
} from './teammate_broadcast.ts';

const TEAM = '3f2b8a4e-1c2d-4e5f-8a9b-0c1d2e3f4a5b';

describe('parseBroadcast', () => {
  test('reads a notice with every target', () => {
    const source = [
      '---',
      'id: 0001-pause-deploys',
      'kind: notice   # read now',
      '# a comment',
      'targets:',
      '  environment: prod',
      `  teams: ["${TEAM.toUpperCase()}"]`,
      '  channels:',
      '    - stable',
      "    - 'beta'",
      '  versions: [3.1.0, 3.2.0-rc.1]',
      '---',
      '',
      'Stop deploying.\r',
      'Line two.',
      '',
    ].join('\n');

    assert.deepEqual(parseBroadcast('0001-pause-deploys.md', source), {
      id: '0001-pause-deploys',
      kind: 'notice',
      text: 'Stop deploying.\nLine two.',
      environment: 'prod',
      targets: { teams: [TEAM], channels: ['stable', 'beta'], runtimeVersions: ['3.1.0', '3.2.0-rc.1'] },
    });
  });

  test('takes a stop or resume without text or targets', () => {
    assert.deepEqual(parseBroadcast('0002-stop.md', '---\nid: "0002-stop"\nkind: stop\n---\n'), {
      id: '0002-stop',
      kind: 'stop',
      text: '',
      environment: null,
      targets: {},
    });
  });

  test('rejects what the harness or the format would not take', () => {
    const cases: [string, string, RegExp][] = [
      ['0001-a.md', '---\nid: 0001-b\nkind: stop\n---\n', /"id" must be the file name without \.md: 0001-a/],
      ['0001-A.md', '---\nid: 0001-A\nkind: stop\n---\n', /file name must be/],
      ['001-a.md', '---\nid: 001-a\nkind: stop\n---\n', /file name must be/],
      ['0001-a.txt', '---\nid: 0001-a\nkind: stop\n---\n', /file name must be/],
      ['0001-a.md', '---\nkind: stop\n---\n', /"id" must be/],
      ['0001-a.md', '---\nid: 0001-a\nkind: halt\n---\n', /"kind" must be one of/],
      ['0001-a.md', '---\nid: 0001-a\nkind: notice\n---\n  \n', /a notice needs text/],
      ['0001-a.md', `---\nid: 0001-a\nkind: notice\n---\n${'x'.repeat(4001)}`, /longer than 4000/],
      ['0001-a.md', '---\nid: 0001-a\nkind: stop\nexpires: 2026-01-01\n---\n', /unknown field "expires"/],
      ['0001-a.md', '---\nid: 0001-a\nkind: stop\ntargets:\n  team: [x]\n---\n', /unknown field "team"/],
      ['0001-a.md', '---\nid: 0001-a\nkind: stop\ntargets:\n  environment: staging\n---\n', /environment/],
      ['0001-a.md', '---\nid: 0001-a\nkind: stop\ntargets:\n  teams: [not-a-uuid]\n---\n', /team id/],
      ['0001-a.md', '---\nid: 0001-a\nkind: stop\ntargets:\n  teams: []\n---\n', /at least one value/],
      ['0001-a.md', '---\nid: 0001-a\nkind: stop\ntargets:\n  versions: [3.1]\n---\n', /semver/],
      ['0001-a.md', '---\nid: 0001-a\nkind: stop\ntargets:\n  channels: [a, a]\n---\n', /twice/],
      ['0001-a.md', '---\nid: 0001-a\nkind: stop\ntargets:\n  channels: stable\n---\n', /must be a list/],
      ['0001-a.md', '---\nid: 0001-a\nkind: stop\nkind: notice\n---\n', /given twice/],
      ['0001-a.md', '---\nid: 0001-a\nkind: stop\ntargets:\n---\n', /has no value/],
      ['0001-a.md', 'id: 0001-a\nkind: stop\n', /must start with a ---/],
      ['0001-a.md', '---\nid: 0001-a\nkind: stop\n', /no closing ---/],
      ['0001-a.md', '---\nid: 0001-a\n  kind: stop\n---\n', /unexpected indentation/],
      ['0001-a.md', '---\nid: "0001-a\nkind: stop\n---\n', /double-quoted/],
    ];

    for (const [name, source, error] of cases) {
      assert.throws(() => parseBroadcast(name, source), error, `${name}: ${JSON.stringify(source.slice(0, 80))}`);
    }
  });
});

describe('addedFiles', () => {
  const file = (object: string) => ({ object, file: true });

  test('lists added files in filename order and ignores the README', () => {
    const base: Listing = new Map([['README.md', file('r1')], ['0001-a.md', file('a')]]);
    const head: Listing = new Map([
      ['README.md', file('r2')],
      ['0001-a.md', file('a')],
      ['0003-c.md', file('c')],
      ['0002-b.md', file('b')],
    ]);
    assert.deepEqual(addedFiles(base, head), { added: ['0002-b.md', '0003-c.md'], errors: [] });
    assert.deepEqual(addedFiles(new Map(), new Map([['README.md', file('r')]])), { added: [], errors: [] });
  });

  test('refuses modified, deleted, renamed and non-file entries', () => {
    const base: Listing = new Map([['0001-a.md', file('a')], ['0002-b.md', file('b')]]);
    const head: Listing = new Map([
      ['0001-a.md', file('changed')],
      ['0003-b.md', file('b')],
      ['nested', { object: 't', file: false }],
    ]);
    const { added, errors } = addedFiles(base, head);
    assert.deepEqual(added, ['0003-b.md']);
    assert.equal(errors.length, 3);
    assert.match(errors.join('\n'), /0001-a\.md was modified; broadcast files are append-only/);
    assert.match(errors.join('\n'), /0002-b\.md was deleted or renamed/);
    assert.match(errors.join('\n'), /nested must be a plain file/);
  });

  test('parseAdded reports every bad file, prefixed with its path', () => {
    const files: Record<string, string> = {
      '0001-a.md': '---\nid: 0001-a\nkind: stop\n---\n',
      '0002-b.md': '---\nid: 0002-x\nkind: stop\n---\n',
      'notes.md': '---\n---\n',
    };
    const { broadcasts, errors } = parseAdded(Object.keys(files), (name) => files[name]);
    assert.deepEqual(broadcasts.map((broadcast) => broadcast.id), ['0001-a']);
    assert.equal(errors.length, 2);
    assert.match(errors[0], /^teammates\/broadcasts\/0002-b\.md: "id" must be/);
    assert.match(errors[1], /^teammates\/broadcasts\/notes\.md: the file name must be/);
  });
});

test('requestBody has exactly the wire fields, without the environment', () => {
  const broadcast = parseBroadcast(
    '0004-d.md',
    '---\nid: 0004-d\nkind: notice\ntargets:\n  environment: dev\n  versions: [1.0.0]\n---\nHi',
  );
  const commit = 'a'.repeat(40);
  assert.equal(
    JSON.stringify(requestBody(broadcast, { commit, pr: 12, author: 'octo' })),
    `{"id":"0004-d","kind":"notice","text":"Hi","targets":{"runtimeVersions":["1.0.0"]},"source":{"commit":"${commit}","pr":12,"author":"octo"}}`,
  );
});

test('mergedPullRequest takes the merged pull request or null', () => {
  assert.equal(mergedPullRequest([{ number: 3, merged_at: null }, { number: 7, merged_at: '2026-01-01' }]), 7);
  assert.equal(mergedPullRequest([{ number: 3, merged_at: null }]), null);
  assert.equal(mergedPullRequest({ message: 'Not Found' }), null);
});

describe('sendAll', () => {
  const source = { commit: 'b'.repeat(40), pr: null, author: 'octo' };
  const planned: Planned[] = ['0001-a', '0002-b', '0003-c'].map((id, index) => ({
    id,
    environment: index === 1 ? 'prod' : null,
    body: { id, kind: 'notice', text: 'secret words', targets: {}, source },
  }));

  test('sends this environment broadcasts in order and logs no text', async () => {
    const sent: string[] = [];
    const lines: string[] = [];
    const statuses = [201, 200];
    const ok = await sendAll(
      planned,
      'dev',
      async (body) => {
        sent.push(JSON.parse(body).id);
        return { status: statuses.shift() ?? 500, text: '{"deliveries":4}' };
      },
      (line) => lines.push(line),
    );

    assert.equal(ok, true);
    assert.deepEqual(sent, ['0001-a', '0003-c']);
    assert.deepEqual(lines, [
      '0001-a dev: 201 sent, deliveries 4',
      '0003-c dev: 200 already sent with the same content, deliveries 4',
    ]);
  });

  test('stops at a conflict or any other answer', async () => {
    for (const status of [409, 400, 500]) {
      const sent: string[] = [];
      const lines: string[] = [];
      const ok = await sendAll(
        planned,
        'prod',
        async (body) => {
          sent.push(JSON.parse(body).id);
          return { status, text: 'secret words' };
        },
        (line) => lines.push(line),
      );

      assert.equal(ok, false, String(status));
      assert.deepEqual(sent, ['0001-a'], String(status));
      assert.doesNotMatch(lines.join('\n'), /secret/);
    }
  });
});
