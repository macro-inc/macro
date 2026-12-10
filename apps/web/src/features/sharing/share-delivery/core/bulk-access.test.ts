import { err, ok } from 'neverthrow';
import { describe, expect, it } from 'vitest';
import {
  type AccessChangeResult,
  type AccessItem,
  type AccessOutcome,
  anyAccessChanged,
  directRemovals,
  foldAccessRetry,
  type ItemAccess,
  type ItemAccessChange,
  planAccessChange,
  planAccessRetry,
  readItemAccess,
  recipientKey,
  retrySweepsAdded,
  summarizeAccess,
  summarizeAccessChange,
  unplannedLinkSweeps,
} from './bulk-access';
import { type ChannelAccessLevel, itemKey, type ShareKind } from './share-item';

const OWNER = 'macro|owner@example.com';

const access = (overrides: Partial<ItemAccess> = {}): ItemAccess => ({
  channels: new Map(),
  people: new Map(),
  link: undefined,
  team: false,
  ...overrides,
});

const loaded = (
  id: string,
  overrides: Partial<ItemAccess> = {},
  kind: ShareKind = 'document'
): AccessItem => ({
  kind,
  id,
  name: id,
  state: { t: 'loaded', access: access(overrides), refreshing: false },
});

const notOwned = (id: string): AccessItem => ({
  kind: 'document',
  id,
  name: id,
  state: { t: 'not-owner' },
});

const channels = (
  ...entries: [string, ChannelAccessLevel][]
): ReadonlyMap<string, ChannelAccessLevel> => new Map(entries);

const key = (id: string, kind: ShareKind = 'document') => itemKey({ kind, id });

describe('readItemAccess', () => {
  it('keeps channels, direct grants, link and team access', () => {
    const read = readItemAccess(
      'document',
      {
        channelSharePermissions: [
          { channel_id: 'team-channel', access_level: 'edit' },
          { channel_id: 'dm', access_level: 'view' },
        ],
        linkShare: 'PUBLIC',
        teamShareAccessLevel: 'comment',
      },
      [{ userId: 'macro|guest@example.com', accessLevel: 'comment' }],
      OWNER
    );

    expect(read).toEqual(
      access({
        channels: channels(['team-channel', 'edit'], ['dm', 'view']),
        people: new Map([['macro|guest@example.com', 'comment']]),
        link: 'PUBLIC',
        team: true,
      })
    );
  });

  it('never lists the owner as a person with access', () => {
    const read = readItemAccess(
      'document',
      null,
      [
        { userId: OWNER, accessLevel: 'owner' },
        { userId: OWNER, accessLevel: 'edit' },
      ],
      OWNER
    );

    expect(read.people.size).toBe(0);
  });

  it('ignores settings the kind cannot change here', () => {
    const policy = {
      channelSharePermissions: [{ channel_id: 'c1', access_level: 'view' }],
      linkShare: 'PUBLIC',
      teamShareAccessLevel: 'view',
    };
    const grants = [{ userId: 'macro|guest@example.com', accessLevel: 'view' }];

    expect(readItemAccess('database', policy, grants, OWNER).link).toBe(
      undefined
    );
    const email = readItemAccess('email', policy, grants, OWNER);
    expect(email.team).toBe(false);
    expect(email.link).toBe(undefined);
    const form = readItemAccess('form', policy, grants, OWNER);
    expect(form.channels.size).toBe(1);
    expect(form.people.size).toBe(0);
  });

  it('treats no team level as team access off', () => {
    expect(
      readItemAccess('document', { teamShareAccessLevel: null }, [], OWNER).team
    ).toBe(false);
  });
});

describe('summarizeAccess', () => {
  it('reports a recipient and link scope shared by every item', () => {
    const shared = {
      channels: channels(['c1', 'edit']),
      link: 'PUBLIC' as const,
    };
    const summary = summarizeAccess([
      loaded('a', shared),
      loaded('b', shared),
      loaded('c', shared),
    ]);

    expect(summary).toMatchObject({ total: 3, loaded: 3, loading: false });
    expect(summary.recipients).toEqual([
      {
        recipient: { t: 'channel', id: 'c1' },
        key: recipientKey({ t: 'channel', id: 'c1' }),
        items: [key('a'), key('b'), key('c')],
        level: 'edit',
      },
    ]);
    expect(summary.link).toEqual({
      applicable: 3,
      on: [key('a'), key('b'), key('c')],
      scope: 'PUBLIC',
      sweeps: { documents: 3, items: 0, people: 0 },
    });
    expect(summary.team).toEqual({ applicable: 3, on: [] });
    expect(summary.shared).toEqual([key('a'), key('b'), key('c')]);
  });

  it('counts a recipient on 3 of 5 items, most widely shared first', () => {
    const summary = summarizeAccess([
      loaded('a', { channels: channels(['c1', 'view']), link: 'PUBLIC' }),
      loaded('b', {
        channels: channels(['c1', 'edit'], ['c2', 'view']),
        link: 'TEAM',
      }),
      loaded('c', { channels: channels(['c1', 'view']), team: true }),
      loaded('d'),
      loaded('e', { people: new Map([['macro|guest@example.com', 'view']]) }),
    ]);

    expect(
      summary.recipients.map(({ recipient, items, level }) => ({
        recipient,
        count: items.length,
        level,
      }))
    ).toEqual([
      { recipient: { t: 'channel', id: 'c1' }, count: 3, level: 'mixed' },
      { recipient: { t: 'channel', id: 'c2' }, count: 1, level: 'view' },
      {
        recipient: { t: 'person', id: 'macro|guest@example.com' },
        count: 1,
        level: 'view',
      },
    ]);
    expect(summary.link).toEqual({
      applicable: 5,
      on: [key('a'), key('b')],
      scope: 'mixed',
      sweeps: { documents: 2, items: 0, people: 0 },
    });
    expect(summary.team).toEqual({ applicable: 5, on: [key('c')] });
    expect(summary.shared).toEqual([key('a'), key('b'), key('c'), key('e')]);
  });

  it('leaves items the viewer cannot change out of every count', () => {
    const items = [
      loaded('a', { channels: channels(['c1', 'view']), link: 'PUBLIC' }),
      notOwned('b'),
      loaded('c', { channels: channels(['c1', 'view']) }),
      notOwned('d'),
      loaded('e'),
    ];
    const summary = summarizeAccess(items);

    expect(summary.total).toBe(5);
    expect(summary.loaded).toBe(3);
    expect(summary.locked.map(({ id }) => id)).toEqual(['b', 'd']);
    expect(summary.recipients[0]?.items).toEqual([key('a'), key('c')]);
    expect(summary.link.applicable).toBe(3);
    expect(
      planAccessChange(items, { t: 'restrict' }).map(({ item }) => item.id)
    ).toEqual(['a', 'c']);
  });

  it('counts only kinds with link or team sharing as applicable', () => {
    const summary = summarizeAccess([
      loaded('doc', { link: 'TEAM', team: true }),
      loaded('folder', {}, 'project'),
      loaded('thread', {}, 'email'),
    ]);

    expect(summary.link.applicable).toBe(1);
    expect(summary.team.applicable).toBe(2);
  });

  it('shows and turns off a folder link its own dialog does not offer', () => {
    const policy = { linkShare: 'PUBLIC' };
    const items: AccessItem[] = [
      loaded('doc', {}),
      {
        kind: 'project',
        id: 'folder',
        name: 'folder',
        state: {
          t: 'loaded',
          access: readItemAccess('project', policy, [], OWNER),
          refreshing: false,
        },
      },
    ];

    expect(summarizeAccess(items).link).toMatchObject({
      applicable: 2,
      on: [key('folder', 'project')],
    });
    expect(planAccessChange(items, { t: 'restrict' })).toEqual([
      expect.objectContaining({ item: { kind: 'project', id: 'folder' } }),
    ]);
  });

  it('reports access being read again, so acting waits for it', () => {
    const stale: AccessItem = {
      ...loaded('b'),
      state: { t: 'loaded', access: access(), refreshing: true },
    };

    expect(summarizeAccess([loaded('a')]).refreshing).toBe(false);
    expect(summarizeAccess([loaded('a'), stale]).refreshing).toBe(true);
  });

  it('counts the people turning off a document link would also remove', () => {
    const guest = 'macro|guest@example.com';
    const other = 'macro|other@example.com';
    const summary = summarizeAccess([
      loaded('a', { link: 'PUBLIC', people: new Map([[guest, 'view']]) }),
      loaded('b', {
        link: 'TEAM',
        people: new Map([
          [guest, 'edit'],
          [other, 'view'],
        ]),
      }),
      // No link to turn off, so its people stay.
      loaded('c', { people: new Map([[other, 'view']]) }),
      // A chat's link turns off without removing anyone.
      loaded(
        'd',
        { link: 'PUBLIC', people: new Map([[guest, 'view']]) },
        'chat'
      ),
    ]);

    expect(summary.link.sweeps).toEqual({ documents: 2, items: 2, people: 2 });
  });

  it('counts folders whose sharing reaches everything inside them', () => {
    const summary = summarizeAccess([
      loaded('f', { channels: channels(['c1', 'view']) }, 'project'),
      loaded(
        'p',
        { people: new Map([['macro|guest@example.com', 'view']]) },
        'project'
      ),
      loaded('t', { team: true }, 'project'),
      loaded('g', {}, 'project'),
      loaded('d', { channels: channels(['c1', 'view']) }),
    ]);

    expect(summary.cascadingFolders).toBe(3);
  });

  it('reports items still loading, unreadable or unsupported', () => {
    const summary = summarizeAccess([
      { kind: 'document', id: 'a', name: 'a', state: { t: 'loading' } },
      { kind: 'document', id: 'b', name: 'b', state: { t: 'failed' } },
      { kind: 'foreign', id: 'c', name: 'c', state: { t: 'unsupported' } },
    ]);

    expect(summary.loading).toBe(true);
    expect(summary.loaded).toBe(0);
    expect(summary.failed.map(({ id }) => id)).toEqual(['b']);
    expect(summary.locked.map(({ id }) => id)).toEqual(['c']);
  });
});

describe('planAccessChange', () => {
  const items = [
    loaded('a', {
      channels: channels(['c1', 'view'], ['c2', 'edit']),
      people: new Map([['macro|guest@example.com', 'view']]),
      link: 'PUBLIC',
      team: true,
    }),
    loaded('b', { channels: channels(['c2', 'view']) }),
    loaded('c'),
  ];

  it('removes a recipient only from the items that have it', () => {
    expect(
      planAccessChange(items, {
        t: 'remove',
        recipient: { t: 'channel', id: 'c2' },
        name: 'c2',
      })
    ).toEqual([
      {
        item: { kind: 'document', id: 'a' },
        name: 'a',
        channels: ['c2'],
        people: [],
        linkOff: false,
        teamOff: false,
      },
      {
        item: { kind: 'document', id: 'b' },
        name: 'b',
        channels: ['c2'],
        people: [],
        linkOff: false,
        teamOff: false,
      },
    ]);
  });

  it('removes a person granted directly', () => {
    const [change, ...rest] = planAccessChange(items, {
      t: 'remove',
      recipient: { t: 'person', id: 'macro|guest@example.com' },
      name: 'Guest',
    });

    expect(rest).toEqual([]);
    expect(change).toMatchObject({
      item: { id: 'a' },
      channels: [],
      people: ['macro|guest@example.com'],
    });
  });

  it('turns off link and team sharing only where it is on', () => {
    expect(planAccessChange(items, { t: 'link-off' })).toEqual([
      expect.objectContaining({
        name: 'a',
        // The document's service removes its directly granted people with it.
        people: ['macro|guest@example.com'],
        linkOff: true,
        teamOff: false,
      }),
    ]);
    expect(planAccessChange(items, { t: 'team-off' })).toEqual([
      expect.objectContaining({ name: 'a', linkOff: false, teamOff: true }),
    ]);
  });

  it('restricts every item to its owner', () => {
    expect(planAccessChange(items, { t: 'restrict' })).toEqual([
      {
        item: { kind: 'document', id: 'a' },
        name: 'a',
        channels: ['c1', 'c2'],
        people: ['macro|guest@example.com'],
        linkOff: true,
        teamOff: true,
      },
      expect.objectContaining({ name: 'b', channels: ['c2'] }),
    ]);
  });

  it('removes people with their own request unless the link change does', () => {
    const guest = 'macro|guest@example.com';
    const held = {
      link: 'PUBLIC' as const,
      people: new Map([[guest, 'view' as const]]),
    };
    const [document] = planAccessChange([loaded('doc', held)], {
      t: 'link-off',
    });
    const [chat] = planAccessChange([loaded('chat', held, 'chat')], {
      t: 'restrict',
    });
    const [unlinked] = planAccessChange(
      [loaded('doc', { people: held.people })],
      { t: 'restrict' }
    );

    expect(document && directRemovals(document)).toEqual([]);
    expect(chat && directRemovals(chat)).toEqual([guest]);
    expect(unlinked && directRemovals(unlinked)).toEqual([guest]);
  });

  it('finds people added since a document link change was planned', () => {
    const guest = 'macro|guest@example.com';
    const added = 'macro|added@example.com';
    const held = {
      link: 'PUBLIC' as const,
      people: new Map([[guest, 'view' as const]]),
    };
    const grants = [
      { userId: guest, accessLevel: 'view' },
      { userId: added, accessLevel: 'edit' },
    ];
    const [document] = planAccessChange([loaded('doc', held)], {
      t: 'link-off',
    });
    // A chat's link turns off without removing anyone.
    const [chat] = planAccessChange([loaded('chat', held, 'chat')], {
      t: 'link-off',
    });

    expect(document && unplannedLinkSweeps(document, grants)).toEqual([added]);
    expect(chat && unplannedLinkSweeps(chat, grants)).toEqual([]);
  });
});

describe('summarizeAccessChange', () => {
  const change = (id: string): ItemAccessChange => ({
    item: { kind: 'document', id },
    name: id,
    channels: ['c1'],
    people: [],
    linkOff: false,
    teamOff: false,
  });
  const action = {
    t: 'remove',
    recipient: { t: 'channel', id: 'c1' },
    name: 'c1',
  } as const;

  it('separates the items that changed from those that failed', () => {
    const outcome = summarizeAccessChange(action, [
      { change: change('a'), result: ok(undefined) },
      { change: change('b'), result: err({ kind: 'not-allowed' }) },
      { change: change('c'), result: ok(undefined) },
    ]);

    expect(outcome.attempted).toBe(3);
    expect(outcome.changed.map(({ name }) => name)).toEqual(['a', 'c']);
    expect(outcome.failed).toEqual([
      { change: change('b'), error: { kind: 'not-allowed' } },
    ]);
  });

  it('retries only what the failed items had left of the first plan', () => {
    const restrict = { t: 'restrict' } as const;
    const first = summarizeAccessChange(restrict, [
      {
        change: { ...change('a'), channels: ['c1', 'c2'] },
        result: err({ kind: 'failed' }),
      },
      { change: change('b'), result: err({ kind: 'failed' }) },
      { change: change('c'), result: err({ kind: 'failed' }) },
    ]);
    // Read again: `a` lost c1 but gained c9 since, `b` has nothing left, `c`
    // could not be read.
    const items = [
      loaded('a', { channels: channels(['c2', 'view'], ['c9', 'edit']) }),
      loaded('b'),
      { kind: 'document', id: 'c', name: 'c', state: { t: 'failed' } },
    ] satisfies AccessItem[];

    const plan = planAccessRetry(items, first);
    expect(plan.changes).toEqual([{ ...change('a'), channels: ['c2'] }]);
    expect([...plan.unread]).toEqual([itemKey({ kind: 'document', id: 'c' })]);
  });

  it('folds a retry into the attempt it retries', () => {
    const first: AccessOutcome = summarizeAccessChange(action, [
      { change: change('a'), result: ok(undefined) },
      { change: change('b'), result: err({ kind: 'failed' }) },
      { change: change('c'), result: err({ kind: 'failed' }) },
      { change: change('d'), result: err({ kind: 'failed' }) },
      { change: change('e'), result: err({ kind: 'failed' }) },
    ]);
    // `d` had nothing left to retry: it shows the change already. `e` could
    // not be read again, so it was not tried and has not changed.
    const plan = {
      changes: [change('b'), change('c')],
      unread: new Set([itemKey({ kind: 'document', id: 'e' })]),
    };
    const retry = foldAccessRetry(first, plan, [
      { change: change('b'), result: ok(undefined) },
      { change: change('c'), result: err({ kind: 'failed' }) },
    ]);

    expect(retry.attempted).toBe(5);
    expect(retry.changed.map(({ name }) => name)).toEqual(['a', 'd', 'b']);
    expect(retry.failed.map(({ change }) => change.name)).toEqual(['e', 'c']);
  });

  it('counts an item changed when part of its writes went through', () => {
    const failed: AccessChangeResult = {
      change: change('a'),
      result: err({ kind: 'failed' }),
    };
    const partly: AccessChangeResult = {
      change: change('b'),
      result: err({ kind: 'not-allowed', partly: true }),
    };

    expect(anyAccessChanged([failed])).toBe(false);
    expect(anyAccessChanged([failed, partly])).toBe(true);
    expect(
      anyAccessChanged([{ change: change('c'), result: ok(undefined) }])
    ).toBe(true);
  });

  it('says whom retrying a document link change removes beyond the first plan', () => {
    const guest = 'macro|guest@example.com';
    const added = 'macro|added@example.com';
    const linkOff = { t: 'link-off' } as const;
    const first = summarizeAccessChange(linkOff, [
      {
        change: {
          ...change('a'),
          channels: [],
          people: [guest],
          linkOff: true,
        },
        result: err({ kind: 'failed' }),
      },
      {
        change: {
          ...change('b'),
          item: { kind: 'chat', id: 'b' },
          channels: [],
          linkOff: true,
        },
        result: err({ kind: 'failed' }),
      },
    ]);
    // Since the first attempt, `a` gained a person, whom its link change
    // removes too. `b` is a chat: its link change removes no one.
    const items = [
      loaded('a', {
        link: 'PUBLIC',
        people: channels([guest, 'view'], [added, 'edit']),
      }),
      loaded(
        'b',
        { link: 'PUBLIC', people: channels([added, 'view']) },
        'chat'
      ),
    ] satisfies AccessItem[];

    const plan = planAccessRetry(items, first);
    const [retryA] = plan.changes;
    expect(retryA?.people).toEqual([guest, added]);
    expect(retrySweepsAdded(items, first)).toBe(1);

    const retry = foldAccessRetry(first, plan, [
      ...(retryA ? [{ change: retryA, result: ok(undefined) }] : []),
    ]);
    const folded = retry.changed.find(({ name }) => name === 'a');
    expect(folded?.people).toEqual([guest, added]);
  });
});
