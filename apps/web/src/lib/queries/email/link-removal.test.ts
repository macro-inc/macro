import type { Link as EmailLink } from '@service-email/generated/schemas';
import { QueryClient } from '@tanstack/solid-query';
import { createMemo, createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  confirmedInboxRemovalIds,
  finishedRemovals,
  forgetInboxRemovals,
  rememberInboxRemoval,
  usableLinks,
  withConfirmedInboxRemovals,
  withInboxRemoved,
} from './link-removal';

const VIEWER = 'macro|self';

const link = (
  id: string,
  fields: Partial<Pick<EmailLink, 'macro_id' | 'removing'>> = {}
): EmailLink =>
  ({
    id,
    macro_id: VIEWER,
    email_address: `${id}@example.com`,
    ...fields,
  }) as EmailLink;

const ids = (links: readonly EmailLink[]) => links.map((it) => it.id);

describe('usableLinks', () => {
  it('leaves out an inbox being removed', () => {
    expect(
      ids(usableLinks([link('a', { removing: true }), link('b')]))
    ).toEqual(['b']);
  });

  it('keeps an inbox from a server that does not report removal', () => {
    expect(
      ids(usableLinks([link('a'), link('b', { removing: false })]))
    ).toEqual(['a', 'b']);
  });
});

describe('confirmed removal state', () => {
  const account = { userId: VIEWER, session: 1 };

  it('survives old-server refetches and stale catalogs after completion', () => {
    const client = new QueryClient();
    const inbox = link('a');
    const oldServer = { links: [inbox, link('b')] };
    rememberInboxRemoval(client, account, inbox);
    for (let read = 0; read < 2; read++) {
      const response = withConfirmedInboxRemovals(client, account, oldServer);
      expect(response.links[0].removing).toBe(true);
      expect(response.links[1].removing).toBeUndefined();
      expect(ids(usableLinks(response.links))).toEqual(['b']);
    }
    expect(finishedRemovals(client, account, { links: [] })).toEqual([inbox]);
    expect(
      withConfirmedInboxRemovals(client, account, oldServer).links[0].removing
    ).toBe(true);
    expect(finishedRemovals(client, account, { links: [] })).toEqual([]);
    expect(oldServer.links[0].removing).toBeUndefined();
    expect(confirmedInboxRemovalIds(new QueryClient(), account).size).toBe(0);
    expect(
      confirmedInboxRemovalIds(client, { ...account, session: 2 }).size
    ).toBe(0);
  });

  it('updates a mounted catalog projection and clears it when the session resets', () => {
    const client = new QueryClient();
    const root = createRoot((dispose) => ({
      dispose,
      removing: createMemo(() =>
        confirmedInboxRemovalIds(client, account).has('a')
      ),
    }));
    try {
      expect(root.removing()).toBe(false);
      rememberInboxRemoval(client, account, link('a'));
      expect(root.removing()).toBe(true);
      forgetInboxRemovals(client);
      expect(root.removing()).toBe(false);
    } finally {
      root.dispose();
    }
  });

  it('preserves a concurrent successful removal when restoring an earlier failed-removal snapshot', () => {
    const client = new QueryClient();
    const beforeEitherRemoval = { links: [link('failed'), link('succeeded')] };
    rememberInboxRemoval(client, account, beforeEitherRemoval.links[1]);
    const restored = withConfirmedInboxRemovals(
      client,
      account,
      beforeEitherRemoval
    );
    expect(ids(usableLinks(restored.links))).toEqual(['failed']);
    expect(restored.links[1].removing).toBe(true);
    expect(beforeEitherRemoval.links[1].removing).toBeUndefined();
  });
});

describe('finishedRemovals', () => {
  const account = { userId: VIEWER, session: 1 };

  it('announces a finished removal only in the initiating tab, once', () => {
    const initiatingTab = new QueryClient();
    const observingTab = new QueryClient();
    const inbox = link('a');
    rememberInboxRemoval(initiatingTab, account, inbox);
    const removing = { links: [link('a', { removing: true })] };
    expect(finishedRemovals(initiatingTab, account, removing)).toEqual([]);
    expect(finishedRemovals(observingTab, account, removing)).toEqual([]);
    expect(finishedRemovals(observingTab, account, { links: [] })).toEqual([]);
    expect(finishedRemovals(initiatingTab, account, { links: [] })).toEqual([
      inbox,
    ]);
    expect(finishedRemovals(initiatingTab, account, { links: [] })).toEqual([]);
  });

  it('does not announce an unconfirmed or delegated removal', () => {
    const client = new QueryClient();
    rememberInboxRemoval(
      client,
      account,
      link('shared', { macro_id: 'macro|owner' })
    );
    expect(finishedRemovals(client, account, { links: [] })).toEqual([]);
  });

  it('forgets pending notices when the account session resets', () => {
    const client = new QueryClient();
    rememberInboxRemoval(client, account, link('a'));
    forgetInboxRemovals(client);
    expect(finishedRemovals(client, account, { links: [] })).toEqual([]);
  });

  it('does not announce removals from another account or sign-in', () => {
    for (const next of [
      { userId: 'macro|other', session: 1 },
      { ...account, session: 2 },
    ]) {
      const client = new QueryClient();
      rememberInboxRemoval(client, account, link('a'));
      expect(finishedRemovals(client, next, { links: [] })).toEqual([]);
      expect(finishedRemovals(client, account, { links: [] })).toEqual([]);
    }
  });
});

describe('withInboxRemoved', () => {
  it('marks the viewer’s own inbox as removing', () => {
    const next = withInboxRemoved([link('a'), link('b')], 'a', VIEWER);
    expect(next).toEqual([link('a', { removing: true }), link('b')]);
  });

  it('drops an inbox shared with the viewer', () => {
    const shared = link('shared', { macro_id: 'macro|owner' });
    expect(
      ids(withInboxRemoved([link('a'), shared], 'shared', VIEWER))
    ).toEqual(['a']);
  });

  it('leaves the list alone when the inbox is not in it', () => {
    const links = [link('a')];
    expect(withInboxRemoved(links, 'missing', VIEWER)).toEqual(links);
  });
});
