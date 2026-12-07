import type { Link as EmailLink } from '@service-email/generated/schemas';
import { QueryClient } from '@tanstack/solid-query';
import { describe, expect, it } from 'vitest';
import {
  finishedRemovals,
  forgetInboxRemovals,
  rememberInboxRemoval,
  usableLinks,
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
