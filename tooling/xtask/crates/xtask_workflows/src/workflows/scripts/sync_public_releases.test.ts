import assert from 'node:assert/strict';
import { tmpdir } from 'node:os';
import { test } from 'node:test';

import {
  type Asset,
  type Release,
  ahead,
  digest,
  main,
  named,
  retarget,
  selected,
  stale,
  unserved,
} from './sync_public_releases.ts';

const SOURCE = 'acme/app-internal';
const TARGET = 'acme/app';

let nextId = 1;

function asset(name: string, content = name, size = content.length): Asset {
  return { id: nextId++, name, size, digest: digest(content), content_type: 'application/octet-stream', state: 'uploaded' };
}

function release(tag: string, published: string | null, assets: Asset[] = [], draft = false): Release {
  return { id: nextId++, tag_name: tag, name: tag, draft, prerelease: false, published_at: published, assets };
}

const feedOf = (repo: string, tag: string, name: string) =>
  JSON.stringify({ platforms: { 'darwin-aarch64': { url: `https://github.com/${repo}/releases/download/${tag}/${name}` } } });

test('mirrors releases published since the start, oldest first, then the channels', () => {
  const since = new Date('2026-01-10T00:00:00Z');
  const cases: { name: string; source: Release[]; expected: string[] }[] = [
    {
      name: 'a release from before the start stays where it is',
      source: [release('v2', '2026-01-11T00:00:00Z'), release('v1', '2026-01-09T00:00:00Z')],
      expected: ['v2'],
    },
    {
      name: 'a release published at the start is mirrored',
      source: [release('v1', '2026-01-10T00:00:00Z')],
      expected: ['v1'],
    },
    {
      name: 'oldest first, whatever order they are listed in',
      source: [release('v3', '2026-01-13T00:00:00Z'), release('v2', '2026-01-12T00:00:00Z')],
      expected: ['v2', 'v3'],
    },
    {
      name: 'a channel is mirrored however old it is, after the releases its feed names',
      source: [release('desktop-stable', '2025-06-01T00:00:00Z'), release('v2', '2026-01-12T00:00:00Z')],
      expected: ['v2', 'desktop-stable'],
    },
    {
      name: 'a draft is never mirrored',
      source: [release('v2', '2026-01-12T00:00:00Z', [], true), release('desktop-stable', null, [], true)],
      expected: [],
    },
  ];
  for (const { name, source, expected } of cases) {
    assert.deepEqual(
      selected(source, since).map((each) => each.tag_name),
      expected,
      name,
    );
  }
});

test('a feed names its files in the public repository', () => {
  const cases: { name: string; feed: string; expected: string }[] = [
    {
      name: 'a download in the source repository',
      feed: feedOf(SOURCE, 'v1', 'app.tar.gz'),
      expected: feedOf(TARGET, 'v1', 'app.tar.gz'),
    },
    {
      name: 'a download elsewhere is left alone',
      feed: feedOf('other/project', 'v1', 'app.tar.gz'),
      expected: feedOf('other/project', 'v1', 'app.tar.gz'),
    },
    {
      name: 'a feed already naming the public repository is unchanged',
      feed: feedOf(TARGET, 'v1', 'app.tar.gz'),
      expected: feedOf(TARGET, 'v1', 'app.tar.gz'),
    },
  ];
  for (const { name, feed, expected } of cases) {
    assert.equal(retarget(feed, SOURCE, TARGET), expected, name);
  }
});

test('copies the files the public release lacks or holds with other content', () => {
  const feed = feedOf(SOURCE, 'v1', 'app.tar.gz');
  const retargeted = retarget(feed, SOURCE, TARGET);
  const feeds = new Map([['latest.json', digest(retargeted)]]);
  const cases: { name: string; source: Asset[]; target: Asset[]; expected: string[] }[] = [
    { name: 'a file the target lacks', source: [asset('app.dmg')], target: [], expected: ['app.dmg'] },
    { name: 'the same file on both sides', source: [asset('app.dmg')], target: [asset('app.dmg')], expected: [] },
    {
      name: 'a file rebuilt at the same size',
      source: [asset('app.dmg', 'new')],
      target: [asset('app.dmg', 'old')],
      expected: ['app.dmg'],
    },
    {
      name: 'a feed whose public copy already names the public files',
      source: [asset('latest.json', feed)],
      target: [asset('latest.json', retargeted)],
      expected: [],
    },
    {
      name: 'a feed whose public copy is of an older version',
      source: [asset('latest.json', feed)],
      target: [asset('latest.json', feedOf(TARGET, 'v0', 'app.tar.gz'))],
      expected: ['latest.json'],
    },
    {
      name: 'a file only the target has is not the source’s to copy',
      source: [],
      target: [asset('old.dmg')],
      expected: [],
    },
    {
      name: 'a file held under a staging name mid-swap is not copied',
      source: [asset('next-app.dmg'), asset('incoming-app.dmg')],
      target: [],
      expected: [],
    },
    {
      name: 'a file whose upload has not finished waits for a later run',
      source: [{ ...asset('app.dmg'), state: 'new' }],
      target: [],
      expected: [],
    },
    {
      name: 'a copy cut short on the target is not a copy',
      source: [asset('app.dmg')],
      target: [{ ...asset('app.dmg'), state: 'new' }],
      expected: ['app.dmg'],
    },
    {
      name: 'without digests, another size',
      source: [{ ...asset('app.dmg', 'longer'), digest: null }],
      target: [{ ...asset('app.dmg', 'short'), digest: null }],
      expected: ['app.dmg'],
    },
    {
      name: 'without digests, a feed is always copied',
      source: [{ ...asset('latest.json', feed), digest: null }],
      target: [{ ...asset('latest.json', retargeted), digest: null }],
      expected: ['latest.json'],
    },
  ];
  for (const { name, source, target, expected } of cases) {
    assert.deepEqual(
      stale(source, target, feeds).map((each) => each.name),
      expected,
      name,
    );
  }
});

test('a feed waits for every file it names', () => {
  const feed = feedOf(TARGET, 'v1', 'app.tar.gz');
  const cases: { name: string; feed: string; target: Release[]; expected: string[] }[] = [
    { name: 'the file is not there yet', feed, target: [release('v1', null)], expected: ['v1/app.tar.gz'] },
    { name: 'the file is on another release', feed, target: [release('v0', null, [asset('app.tar.gz')])], expected: ['v1/app.tar.gz'] },
    { name: 'the file is served', feed, target: [release('v1', null, [asset('app.tar.gz')])], expected: [] },
    {
      name: 'a file named in the source repository is not the target’s to serve',
      feed: feedOf(SOURCE, 'v1', 'app.tar.gz'),
      target: [],
      expected: [],
    },
    { name: 'a feed that names nothing', feed: '{}', target: [], expected: [] },
  ];
  for (const { name, feed, target, expected } of cases) {
    assert.deepEqual(unserved(feed, TARGET, target), expected, name);
  }
});

test('a feed the public repository serves in a later version is ahead', () => {
  const feed = (version: unknown) => JSON.stringify({ version });
  const cases: { name: string; held: string; incoming: string; expected: boolean }[] = [
    { name: 'a later revision', held: feed('2026.1208.1'), incoming: feed('2026.1208.0'), expected: true },
    { name: 'the same version', held: feed('2026.1208.1'), incoming: feed('2026.1208.1'), expected: false },
    { name: 'an earlier version', held: feed('2026.1207.9'), incoming: feed('2026.1208.0'), expected: false },
    { name: 'numbers, not text', held: feed('2026.1208.10'), incoming: feed('2026.1208.9'), expected: true },
    { name: 'a longer version of the same start', held: feed('1.2.1'), incoming: feed('1.2'), expected: true },
    { name: 'a version of another shape', held: feed('2.0.0-beta'), incoming: feed('1.0.0'), expected: false },
    { name: 'a feed without a version', held: '{}', incoming: feed('1.0.0'), expected: false },
    { name: 'a feed that is not JSON', held: 'not found', incoming: feed('1.0.0'), expected: false },
  ];
  for (const { name, held, incoming, expected } of cases) {
    assert.equal(ahead(held, incoming), expected, name);
  }
});

test('reads the tag and file of each download a feed names', () => {
  const feed = JSON.stringify({
    a: `https://github.com/${TARGET}/releases/download/v1/Macro%20Setup.exe`,
    b: `https://github.com/${TARGET}/releases/latest/download/macrod.tar.gz`,
    c: `https://github.com/${TARGET}-internal/releases/download/v1/other.dmg`,
  });
  assert.deepEqual(named(feed, TARGET), ['v1/Macro Setup.exe']);
});

/** What the workflow step gives `main`; releases from 10 January on are its to mirror. */
const ENV = {
  GITHUB_REPOSITORY: SOURCE,
  TARGET_REPOSITORY: TARGET,
  SOURCE_TOKEN: 'source',
  TARGET_TOKEN: 'target',
  SYNC_SINCE: '2026-01-10T00:00:00Z',
  RUNNER_TEMP: tmpdir(),
};

/** One side of the mirror, held in memory behind the API calls `main` makes. */
type Hosted = {
  branch: string;
  latest: string;
  /** Whether the repository runs workflows; unset is off. */
  actions?: boolean;
  releases: (Release & { body: string; target_commitish: string })[];
};

/** Serves `hosts` as the releases API, keeps each file's bytes, and lists every write. */
function serve(hosts: Record<string, Hosted>, files: Map<number, string>) {
  const writes: string[] = [];
  const json = (value: unknown, status = 200) => new Response(JSON.stringify(value), { status });
  const fetcher = async (input: string | URL | Request, init: RequestInit = {}) => {
    const url = new URL(String(input));
    const method = init.method ?? 'GET';
    const [, , owner, name, ...rest] = url.pathname.split('/');
    const repo = `${owner}/${name}`;
    const host = hosts[repo];
    const path = rest.join('/');
    const assetOf = (id: number) => host.releases.flatMap((each) => each.assets).find((each) => each.id === id);
    if (method !== 'GET') {
      writes.push(`${method} ${repo} ${path}${url.search}`);
    }
    if (method === 'GET' && path === 'actions/permissions') {
      return json({ enabled: host.actions ?? false });
    }
    if (method === 'GET' && path === '') {
      return json({ default_branch: host.branch });
    }
    if (method === 'GET' && path === 'releases') {
      return json(Number(url.searchParams.get('page')) === 1 ? host.releases : []);
    }
    if (method === 'GET' && path === 'releases/latest') {
      return json(host.releases.find((each) => each.tag_name === host.latest));
    }
    if (method === 'POST' && path === 'releases') {
      const made = JSON.parse(String(init.body));
      const created = { ...release(made.tag_name, new Date().toISOString()), ...made, assets: [] };
      host.releases.push(created);
      return json(created, 201);
    }
    // `releases/<release>/assets`, `releases/<release>` or `releases/assets/<asset>`.
    const [, second, third] = path.split('/');
    if (method === 'POST' && third === 'assets') {
      const content = await (init.body as Blob).text();
      const made = { ...asset(url.searchParams.get('name') as string, content), content_type: (init.headers as any)['content-type'] };
      files.set(made.id, content);
      (host.releases.find((each) => each.id === Number(second)) as Release).assets.push(made);
      return json(made, 201);
    }
    if (method === 'PATCH' && second !== 'assets') {
      host.latest = (host.releases.find((each) => each.id === Number(second)) as Release).tag_name;
      return json({});
    }
    const found = assetOf(Number(third)) as Asset;
    if (method === 'GET') {
      return files.has(found.id) ? new Response(files.get(found.id)) : json({ message: 'Not Found' }, 404);
    }
    if (method === 'PATCH') {
      found.name = JSON.parse(String(init.body)).name;
      return json(found);
    }
    for (const each of host.releases) {
      each.assets = each.assets.filter((held) => held !== found);
    }
    return new Response(null, { status: 204 });
  };
  return { writes, fetcher };
}

test('a run mirrors new releases without their descriptions, and a second run changes nothing', async (t) => {
  const files = new Map<number, string>();
  const put = (name: string, content: string) => {
    const made = asset(name, content);
    files.set(made.id, content);
    return made;
  };
  const hosted = (tag: string, published: string, assets: Asset[]) => ({
    ...release(tag, published, assets),
    body: 'Fixes a hole nobody should read about yet.',
    target_commitish: 'internal-head',
  });
  const hosts: Record<string, Hosted> = {
    [SOURCE]: {
      branch: 'main',
      latest: 'v2',
      releases: [
        hosted('v2', '2026-01-12T00:00:00Z', [put('app.tar.gz', 'version two')]),
        hosted('v1', '2026-01-01T00:00:00Z', [put('app.tar.gz', 'version one, rebuilt')]),
        hosted('desktop-stable', '2025-06-01T00:00:00Z', [
          put('latest.json', feedOf(SOURCE, 'v2', 'app.tar.gz')),
          put('app.dmg', 'installer two'),
        ]),
      ],
    },
    [TARGET]: {
      branch: 'main',
      latest: 'v1',
      releases: [
        hosted('v1', '2026-01-01T00:00:00Z', [put('app.tar.gz', 'version one')]),
        hosted('desktop-stable', '2025-06-01T00:00:00Z', [
          put('latest.json', feedOf(TARGET, 'v1', 'app.tar.gz')),
          put('app.dmg', 'installer one'),
        ]),
      ],
    },
  };
  const { writes, fetcher } = serve(hosts, files);
  t.mock.method(globalThis, 'fetch', fetcher);
  Object.assign(process.env, ENV);

  await main();

  const read = (tag: string) => {
    const found = hosts[TARGET].releases.find((each) => each.tag_name === tag);
    return found && {
      body: found.body,
      at: found.target_commitish,
      files: Object.fromEntries(found.assets.map((each) => [each.name, files.get(each.id)])),
    };
  };
  assert.deepEqual(read('v2'), { body: '', at: 'main', files: { 'app.tar.gz': 'version two' } }, 'the new release');
  assert.deepEqual(
    read('desktop-stable')?.files,
    { 'latest.json': feedOf(TARGET, 'v2', 'app.tar.gz'), 'app.dmg': 'installer two' },
    'the channel',
  );
  assert.equal(read('v1')?.files['app.tar.gz'], 'version one', 'a release from before the start');
  assert.equal(hosts[TARGET].latest, 'v2', 'the release marked latest');
  assert.deepEqual(
    writes.filter((write) => !write.includes(TARGET)),
    [],
    'writes to the source',
  );

  writes.length = 0;
  await main();
  assert.deepEqual(writes, [], 'writes of a second run');
});

test('a feed stays as it was while a file it names has not arrived', async (t) => {
  const files = new Map<number, string>();
  const put = (name: string, content: string) => {
    const made = asset(name, content);
    files.set(made.id, content);
    return made;
  };
  const hosted = (tag: string, published: string, assets: Asset[]) => ({
    ...release(tag, published, assets),
    body: '',
    target_commitish: 'main',
  });
  const before = feedOf(TARGET, 'v1', 'app.tar.gz');
  const hosts: Record<string, Hosted> = {
    [SOURCE]: {
      branch: 'main',
      latest: 'v1',
      releases: [
        // The feed names a file of a release from before the start, which no run copies.
        hosted('v1', '2026-01-01T00:00:00Z', [put('app.tar.gz', 'one'), put('extra.tar.gz', 'late')]),
        hosted('desktop-stable', '2025-06-01T00:00:00Z', [put('latest.json', feedOf(SOURCE, 'v1', 'extra.tar.gz'))]),
      ],
    },
    [TARGET]: {
      branch: 'main',
      latest: 'v1',
      releases: [
        hosted('v1', '2026-01-01T00:00:00Z', [put('app.tar.gz', 'one')]),
        hosted('desktop-stable', '2025-06-01T00:00:00Z', [put('latest.json', before)]),
      ],
    },
  };
  const { writes, fetcher } = serve(hosts, files);
  t.mock.method(globalThis, 'fetch', fetcher);
  Object.assign(process.env, ENV);

  await main();

  const channel = hosts[TARGET].releases.find((each) => each.tag_name === 'desktop-stable') as Release;
  assert.deepEqual(
    channel.assets.map((each) => files.get(each.id)),
    [before],
  );
  assert.deepEqual(writes, []);
});

/** Both sides with one channel each, for the runs that must change nothing or little. */
function sides(sourceFeed: string, targetFeed: string) {
  const files = new Map<number, string>();
  const put = (name: string, content: string) => {
    const made = asset(name, content);
    files.set(made.id, content);
    return made;
  };
  const hosted = (tag: string, published: string, assets: Asset[]) => ({
    ...release(tag, published, assets),
    body: '',
    target_commitish: 'main',
  });
  const hosts: Record<string, Hosted> = {
    [SOURCE]: {
      branch: 'main',
      latest: 'v1',
      releases: [
        hosted('v1', '2026-01-01T00:00:00Z', [put('app.tar.gz', 'one')]),
        hosted('desktop-stable', '2025-06-01T00:00:00Z', [put('latest.json', sourceFeed), put('app.dmg', 'older installer')]),
      ],
    },
    [TARGET]: {
      branch: 'main',
      latest: 'v1',
      releases: [
        hosted('v1', '2026-01-01T00:00:00Z', [put('app.tar.gz', 'one')]),
        hosted('desktop-stable', '2025-06-01T00:00:00Z', [put('latest.json', targetFeed), put('app.dmg', 'newer installer')]),
      ],
    },
  };
  const channel = () => {
    const found = hosts[TARGET].releases.find((each) => each.tag_name === 'desktop-stable') as Release;
    return Object.fromEntries(found.assets.map((each) => [each.name, files.get(each.id)]));
  };
  return { files, put, hosted, hosts, channel };
}

const versioned = (repo: string, version: string) =>
  JSON.stringify({ version, url: `https://github.com/${repo}/releases/download/v1/app.tar.gz` });

test('a channel the public repository serves in a later version is left alone', async (t) => {
  const ahead = versioned(TARGET, '2026.1208.1');
  const { files, hosts, channel } = sides(versioned(SOURCE, '2026.1208.0'), ahead);
  const { writes, fetcher } = serve(hosts, files);
  t.mock.method(globalThis, 'fetch', fetcher);
  Object.assign(process.env, ENV);

  await main();

  assert.deepEqual(channel(), { 'latest.json': ahead, 'app.dmg': 'newer installer' });
  assert.deepEqual(writes, []);
});

test('nothing is mirrored while the public repository runs workflows', async (t) => {
  const { files, put, hosted, hosts } = sides(versioned(SOURCE, '2'), versioned(TARGET, '1'));
  hosts[SOURCE].releases.push(hosted('v2', '2026-01-12T00:00:00Z', [put('app.tar.gz', 'two')]));
  hosts[TARGET].actions = true;
  const { writes, fetcher } = serve(hosts, files);
  t.mock.method(globalThis, 'fetch', fetcher);
  Object.assign(process.env, ENV);

  await assert.rejects(main(), /Actions is on/);

  assert.deepEqual(writes, []);
});

test('a release that cannot be copied fails the run without stopping the others', async (t) => {
  const { files, put, hosted, hosts, channel } = sides(versioned(SOURCE, '2'), versioned(TARGET, '1'));
  const lost = asset('app.tar.gz', 'never stored');
  hosts[SOURCE].releases.push(hosted('v2', '2026-01-12T00:00:00Z', [lost]));
  hosts[SOURCE].releases.push(hosted('v3', '2026-01-13T00:00:00Z', [put('app.tar.gz', 'three')]));
  hosts[SOURCE].latest = 'v2';
  const { fetcher } = serve(hosts, files);
  t.mock.method(globalThis, 'fetch', fetcher);
  Object.assign(process.env, ENV);

  await assert.rejects(main(), /could not mirror v2/);

  const copied = hosts[TARGET].releases.find((each) => each.tag_name === 'v3') as Release;
  assert.deepEqual(copied.assets.map((each) => files.get(each.id)), ['three'], 'the release after the failed one');
  assert.equal(channel()['latest.json'], versioned(TARGET, '2'), 'the channel');
  assert.equal(hosts[TARGET].latest, 'v1', 'the latest mark stays off a release that is not whole');
});
