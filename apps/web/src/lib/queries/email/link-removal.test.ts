import type { Link as EmailLink } from '@service-email/generated/schemas';
import { QueryClient } from '@tanstack/solid-query';
import { createMemo, createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  beginInboxRemoval,
  confirmedInboxRemovalIds,
  finishedRemovals,
  forgetInboxRemovals,
  rememberInboxRemoval,
  rollbackInboxRemoval,
  usableLinks,
  withInboxRemovals,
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

  it('keeps another pending disconnect disabled through a successful disconnect refetch, then restores it on failure', () => {
    const client = new QueryClient();
    const response = { links: [link('succeeded'), link('pending')] };
    const finishFirst = beginInboxRemoval(client, account, link('succeeded'));
    const finishSecond = beginInboxRemoval(client, account, link('pending'));
    rememberInboxRemoval(client, account, response.links[0]);
    finishFirst.finish();

    expect(
      ids(usableLinks(withInboxRemovals(client, account, response).links))
    ).toEqual([]);
    // A failed request has no durable confirmation or completion notification.
    finishSecond.finish();
    expect(
      ids(usableLinks(withInboxRemovals(client, account, response).links))
    ).toEqual(['pending']);
    expect(finishedRemovals(client, account, { links: [] })).toEqual([
      response.links[0],
    ]);
  });

  it('survives old-server refetches and stale catalogs after completion', () => {
    const client = new QueryClient();
    const inbox = link('a');
    const oldServer = { links: [inbox, link('b')] };
    rememberInboxRemoval(client, account, inbox);
    for (let read = 0; read < 2; read++) {
      const response = withInboxRemovals(client, account, oldServer);
      expect(response.links[0].removing).toBe(true);
      expect(response.links[1].removing).toBeUndefined();
      expect(ids(usableLinks(response.links))).toEqual(['b']);
    }
    expect(finishedRemovals(client, account, { links: [] })).toEqual([inbox]);
    expect(
      withInboxRemovals(client, account, oldServer).links[0].removing
    ).toBe(true);
    expect(finishedRemovals(client, account, { links: [] })).toEqual([]);
    expect(oldServer.links[0].removing).toBeUndefined();
    expect(confirmedInboxRemovalIds(new QueryClient(), account).size).toBe(0);
    expect(
      confirmedInboxRemovalIds(client, { ...account, session: 2 }).size
    ).toBe(0);
  });

  it('scopes pending removals to their tab and session and clears them independently', () => {
    const client = new QueryClient();
    const response = {
      links: [link('owned'), link('shared', { macro_id: 'macro|other' })],
    };
    const finishFirst = beginInboxRemoval(client, account, link('owned'));
    const finishSecond = beginInboxRemoval(client, account, link('owned'));
    beginInboxRemoval(client, account, response.links[1]);
    finishFirst.finish();
    const pending = withInboxRemovals(client, account, response);
    expect(ids(pending.links)).toEqual(['owned']);
    expect(ids(usableLinks(pending.links))).toEqual([]);
    expect(withInboxRemovals(new QueryClient(), account, response)).toEqual(
      response
    );
    expect(
      withInboxRemovals(client, { ...account, session: 2 }, response)
    ).toEqual(response);
    expect(
      withInboxRemovals(client, { ...account, userId: 'macro|other' }, response)
    ).toEqual(response);

    forgetInboxRemovals(client);
    const finishNewSession = beginInboxRemoval(
      client,
      { ...account, session: 2 },
      link('owned')
    );
    finishSecond.finish();
    expect(
      ids(
        usableLinks(
          withInboxRemovals(client, { ...account, session: 2 }, response).links
        )
      )
    ).toEqual(['shared']);
    finishNewSession.finish();
    expect(
      withInboxRemovals(client, { ...account, session: 2 }, response)
    ).toEqual(response);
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

  it.each([false, true])(
    'restores two failed disconnects in either settlement order (reverse=%s)',
    (reverse) => {
      const client = new QueryClient();
      let current = { links: [link('a'), link('b')] };
      const first = beginInboxRemoval(client, account, current.links[0]);
      current = withInboxRemovals(client, account, current);
      const second = beginInboxRemoval(client, account, current.links[1]);
      current = withInboxRemovals(client, account, current);
      const requests = reverse ? [second, first] : [first, second];

      requests[0].finish();
      current = rollbackInboxRemoval(
        client,
        account,
        current,
        requests[0].link
      );
      expect(ids(usableLinks(current.links))).toEqual([requests[0].link.id]);
      requests[1].finish();
      current = rollbackInboxRemoval(
        client,
        account,
        current,
        requests[1].link
      );
      expect(ids(usableLinks(current.links))).toEqual(['a', 'b']);
    }
  );

  it('does not restore a successfully removed shared inbox when another disconnect fails', () => {
    const client = new QueryClient();
    let current = {
      links: [link('failed'), link('shared', { macro_id: 'macro|other' })],
    };
    const failed = beginInboxRemoval(client, account, current.links[0]);
    current = withInboxRemovals(client, account, current);
    const shared = beginInboxRemoval(client, account, current.links[1]);
    current = withInboxRemovals(client, account, current);
    shared.finish();
    failed.finish();
    current = rollbackInboxRemoval(client, account, current, failed.link);
    expect(ids(usableLinks(current.links))).toEqual(['failed']);
  });

  it('restores the original state after overlapping requests for the same inbox both fail', () => {
    const client = new QueryClient();
    let current = { links: [link('a')] };
    const first = beginInboxRemoval(client, account, current.links[0]);
    current = withInboxRemovals(client, account, current);
    const second = beginInboxRemoval(client, account, current.links[0]);
    first.finish();
    current = rollbackInboxRemoval(client, account, current, first.link);
    expect(ids(usableLinks(current.links))).toEqual([]);
    second.finish();
    current = rollbackInboxRemoval(client, account, current, second.link);
    expect(ids(usableLinks(current.links))).toEqual(['a']);
  });

  it('preserves a concurrent successful removal when restoring an earlier failed-removal snapshot', () => {
    const client = new QueryClient();
    const beforeEitherRemoval = { links: [link('failed'), link('succeeded')] };
    rememberInboxRemoval(client, account, beforeEitherRemoval.links[1]);
    const restored = withInboxRemovals(client, account, beforeEitherRemoval);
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
